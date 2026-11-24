//! The RIFX chunk tree and what is read from it: version, comps, footage, effects, fonts and render outputs.

use crate::{AepComp, AepFootage, AepInfo, FootageKind, RenderQueueItem, file_name};
use std::collections::{BTreeSet, HashMap};

/// Guards against a damaged file that nests lists without end.
const MAX_DEPTH: usize = 96;
const MAX_LIST: usize = 20_000;

enum Node<'a> {
    Chunk([u8; 4], &'a [u8]),
    List([u8; 4], Vec<Node<'a>>),
}

pub(crate) fn be32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|s| u16::from_be_bytes([s[0], s[1]]))
}

fn chunks(b: &[u8], depth: usize) -> Vec<Node<'_>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= b.len() && out.len() < MAX_LIST {
        let id = [b[at], b[at + 1], b[at + 2], b[at + 3]];
        let size = be32(b, at + 4).unwrap_or(0) as usize;
        let start = at + 8;
        let Some(data) = b.get(start..start.saturating_add(size)) else { break };
        if &id == b"LIST" && data.len() >= 4 && &data[0..4] == b"btdk" {
            // A text document: its body is text ("<< /0 << ... >> >>"), not chunks.
            out.push(Node::Chunk(*b"btdk", &data[4..]));
        } else if &id == b"LIST" && data.len() >= 4 && depth < MAX_DEPTH {
            out.push(Node::List([data[0], data[1], data[2], data[3]], chunks(&data[4..], depth + 1)));
        } else {
            out.push(Node::Chunk(id, data));
        }
        at = start + size + (size & 1);
    }
    out
}

/// The program version in a `head` chunk, as (major, minor, build). Bits of the u32 at offset 4, from the top: the
/// major version is bits 1–5 followed by bits 10–12, the minor bits 13–16, and the low byte is the build. Checked
/// against files saved by After Effects 23 to 27.
pub fn version_of(head: &[u8]) -> Option<(u32, u32, u32)> {
    let v = be32(head, 4)?;
    let major = ((v >> 26) & 0x1f) << 3 | ((v >> 19) & 0x7);
    let minor = (v >> 15) & 0xf;
    let build = v & 0xff;
    (major >= 5).then_some((major, minor, build))
}

pub(crate) fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Font names in a text document: `/CoolTypeFont /0 << /0 (` then a UTF-16 string (with a BOM) up to `)`.
fn fonts_in(data: &[u8], out: &mut BTreeSet<String>) {
    const MARK: &[u8] = b"/CoolTypeFont /0 << /0 (\xfe\xff";
    let mut at = 0;
    while let Some(i) = find(&data[at..], MARK) {
        let start = at + i + MARK.len();
        let mut units = Vec::new();
        let mut j = start;
        while j + 1 < data.len() && units.len() < 128 {
            let (hi, lo) = (data[j], data[j + 1]);
            // A backslash escapes the next byte; a lone ")" ends the string.
            if hi == b'\\' {
                j += 1;
                continue;
            }
            if hi == b')' {
                break;
            }
            units.push(u16::from_be_bytes([hi, lo]));
            j += 2;
        }
        if let Ok(name) = String::from_utf16(&units)
            && !name.is_empty()
            && name.chars().all(|c| !c.is_control())
        {
            out.insert(name);
        }
        at = j.max(start);
    }
}

#[derive(Default)]
struct Walk {
    comps: Vec<AepComp>,
    footage_items: Vec<AepFootage>,
    footage: BTreeSet<String>,
    effects: Vec<String>,
    fonts: BTreeSet<String>,
    outputs: BTreeSet<String>,
    /// How many layers use each item as their source.
    uses: HashMap<u32, u32>,
    /// The render queue's comp ids, in queue order.
    queued: Vec<u32>,
    /// Each render queue item's output module: template name, file name and folder.
    output_modules: Vec<(Option<String>, Option<String>, Option<String>)>,
}

fn text(data: &[u8]) -> String {
    String::from_utf8_lossy(data.split(|b| *b == 0).next().unwrap_or(&[])).into_owned()
}

fn chunk<'a>(nodes: &'a [Node], id: &[u8; 4]) -> Option<&'a [u8]> {
    nodes.iter().find_map(|c| match c {
        Node::Chunk(cid, d) if cid == id => Some(*d),
        _ => None,
    })
}

fn list<'a>(nodes: &'a [Node<'a>], kind: &[u8; 4]) -> Option<&'a [Node<'a>]> {
    nodes.iter().find_map(|c| match c {
        Node::List(k, children) if k == kind => Some(children.as_slice()),
        _ => None,
    })
}

/// The `fullpath` in an `alas` chunk, and whether it names a folder.
fn alias(data: &[u8]) -> Option<(String, bool)> {
    let v = serde_json::from_slice::<serde_json::Value>(data).ok()?;
    let p = v.get("fullpath")?.as_str().filter(|p| !p.is_empty())?;
    Some((p.to_string(), v.get("target_is_folder").and_then(|f| f.as_bool()) == Some(true)))
}

fn comp_of(idta: &[u8], name: Option<&[u8]>, cdta: &[u8], folder: &str) -> Option<AepComp> {
    let id = be32(idta, 16)?;
    let (step, scale) = (be32(cdta, 4)?, be32(cdta, 8)?);
    let (length, length_scale) = (be32(cdta, 44)?, be32(cdta, 48)?);
    let (width, height) = (be16(cdta, 140)? as u32, be16(cdta, 142)? as u32);
    if step == 0 || length_scale == 0 || width == 0 || height == 0 {
        return None;
    }
    Some(AepComp {
        id,
        name: name.map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default(),
        folder: folder.to_string(),
        width,
        height,
        frame_rate: scale as f64 / step as f64,
        duration: length as f64 / length_scale as f64,
        layers: 0,
        used_in: 0,
    })
}

/// A footage item: its file (from `Pin` > `Als2` > `alas`), or a solid; size from `Pin` > `sspc`.
fn footage_of(idta: &[u8], name: Option<&[u8]>, children: &[Node], folder: &str) -> Option<AepFootage> {
    let id = be32(idta, 16)?;
    let pin = list(children, b"Pin ")?;
    let path =
        list(pin, b"Als2").and_then(|a| chunk(a, b"alas")).and_then(alias).filter(|(_, dir)| !dir).map(|(p, _)| p);
    let sspc = chunk(pin, b"sspc");
    let solid = sspc.and_then(|d| d.get(22..26)) == Some(b"Soli");
    let size = sspc.and_then(|d| Some((be32(d, 30)?, be32(d, 34)?))).filter(|(w, h)| *w > 0 && *h > 0);
    let own = name.map(|n| String::from_utf8_lossy(n).into_owned()).filter(|n| !n.is_empty());
    Some(AepFootage {
        id,
        name: own.or_else(|| path.as_deref().map(file_name)),
        kind: if path.is_some() {
            FootageKind::File
        } else if solid {
            FootageKind::Solid
        } else {
            FootageKind::Other
        },
        path,
        folder: folder.to_string(),
        width: size.map(|s| s.0),
        height: size.map(|s| s.1),
        used_in: 0,
    })
}

/// The render queue: the comp ids in `list` > `ldat` (the header `lhd3` says how many items and how big each is),
/// and each `LItm`'s output module (`LOm `): template name, file name and folder.
fn render_queue(children: &[Node], w: &mut Walk) {
    if let Some(l) = list(children, b"list")
        && let (Some(head), Some(data)) = (chunk(l, b"lhd3"), chunk(l, b"ldat"))
        && let (Some(count), Some(size)) = (be32(head, 8), be32(head, 16))
        && size >= 12
    {
        for i in 0..count as usize {
            match be32(data, i * size as usize + 8) {
                Some(id) => w.queued.push(id),
                None => break,
            }
        }
    }
    for item in children {
        if let Node::List(kind, parts) = item
            && kind == b"LItm"
            && let Some(om) = list(parts, b"LOm ")
        {
            // Its Utf8 chunks are "{}", then the output module template's name, then the file name.
            let names: Vec<String> = om
                .iter()
                .filter_map(|c| match c {
                    Node::Chunk([b'U', b't', b'f', b'8'], d) => Some(String::from_utf8_lossy(d).into_owned()),
                    _ => None,
                })
                .collect();
            let folder = list(om, b"Als2").and_then(|a| chunk(a, b"alas")).and_then(alias).map(|(p, _)| p);
            let named = |i: usize| names.get(i).filter(|n| !n.is_empty()).cloned();
            w.output_modules.push((named(1), named(2), folder));
        }
    }
}

fn walk(nodes: &[Node], parents: &mut Vec<[u8; 4]>, folders: &mut Vec<String>, w: &mut Walk) {
    for node in nodes {
        match node {
            Node::List(kind, children) => {
                let mut entered_folder = false;
                if kind == b"Item"
                    && let Some(idta) = chunk(children, b"idta")
                {
                    let name = chunk(children, b"Utf8");
                    let folder = folders.join("/");
                    match be16(idta, 0) {
                        // A folder: everything inside it goes under its name.
                        Some(1) => {
                            folders.push(name.map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default());
                            entered_folder = true;
                        }
                        Some(4) => {
                            if let Some(cdta) = chunk(children, b"cdta")
                                && let Some(mut c) = comp_of(idta, name, cdta, &folder)
                            {
                                // Its layers, and which item each one shows.
                                for layer in children {
                                    if let Node::List(kind, parts) = layer
                                        && kind == b"Layr"
                                    {
                                        c.layers += 1;
                                        if let Some(id) =
                                            chunk(parts, b"ldta").and_then(|d| be32(d, 40)).filter(|id| *id != 0)
                                        {
                                            *w.uses.entry(id).or_default() += 1;
                                        }
                                    }
                                }
                                w.comps.push(c);
                            }
                        }
                        Some(7) => w.footage_items.extend(footage_of(idta, name, children, &folder)),
                        _ => {}
                    }
                }
                if kind == b"EfDf" {
                    for c in children {
                        if let Node::Chunk(id, d) = c
                            && id == b"tdmn"
                        {
                            let name = text(d);
                            if !name.is_empty() && !w.effects.contains(&name) {
                                w.effects.push(name);
                            }
                        }
                    }
                }
                if kind == b"LRdr" {
                    render_queue(children, w);
                }
                parents.push(*kind);
                walk(children, parents, folders, w);
                parents.pop();
                if entered_folder {
                    folders.pop();
                }
            }
            Node::Chunk(id, data) => {
                if id == b"alas" {
                    let Some((p, is_folder)) = alias(data) else { continue };
                    if parents.iter().any(|k| k == b"LRdr") {
                        w.outputs.insert(p);
                    } else if !is_folder {
                        w.footage.insert(p);
                    }
                } else if id == b"btdk" {
                    fonts_in(data, &mut w.fonts);
                }
            }
        }
    }
}

/// Everything read from the chunks (the XMP packet is read separately). `bytes` starts with `RIFX`.
pub(crate) fn read(bytes: &[u8]) -> AepInfo {
    let size = be32(bytes, 4).unwrap_or(0) as usize;
    let body = &bytes[12..(8 + size).min(bytes.len()).max(12)];
    let nodes = chunks(body, 0);
    let mut info = AepInfo::default();
    if let Some(head) = chunk(&nodes, b"head")
        && let Some((major, minor, build)) = version_of(head)
    {
        info.saved_with = Some(format!("{major}.{minor}"));
        info.major = Some(major);
        info.build = Some(build);
    }
    let mut w = Walk::default();
    walk(&nodes, &mut Vec::new(), &mut Vec::new(), &mut w);
    let used = |id: u32| w.uses.get(&id).copied().unwrap_or(0);
    info.comps = w.comps;
    for c in &mut info.comps {
        c.used_in = used(c.id);
    }
    info.footage_items = w.footage_items;
    for f in &mut info.footage_items {
        f.used_in = used(f.id);
    }
    // Output modules only belong to queue items when there is one for each; otherwise which is which isn't known.
    let modules = (w.output_modules.len() == w.queued.len()).then_some(w.output_modules);
    info.render_queue = w
        .queued
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let (template, file, folder) = modules.as_ref().map(|m| m[i].clone()).unwrap_or_default();
            RenderQueueItem {
                comp_id: *id,
                comp_name: info.comps.iter().find(|c| c.id == *id).map(|c| c.name.clone()),
                output_template: template,
                output_file: file,
                output_folder: folder,
            }
        })
        .collect();
    info.footage = w.footage.into_iter().collect();
    info.effects = w.effects;
    info.fonts = w.fonts.into_iter().collect();
    info.render_outputs = w.outputs.into_iter().collect();
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_versions_of_real_files() {
        let v = |hex: u32| {
            version_of(&[0, 0, 0, 0, (hex >> 24) as u8, (hex >> 16) as u8, (hex >> 8) as u8, hex as u8]).unwrap()
        };
        assert_eq!(v(0x0f98842d), (27, 1, 45));
        assert_eq!(v(0x0f900417), (26, 0, 23));
        assert_eq!(v(0x0f8b0461).0, 25);
        assert_eq!(v(0x0f032603).0, 24);
        assert_eq!(v(0x0b3a8634).0, 23);
    }
}
