//! A small but real-shaped `.aep`, built in code for the tests, so no real project file is needed or shipped.

fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend((data.len() as u32).to_be_bytes());
    v.extend(data);
    if data.len() % 2 == 1 {
        v.push(0);
    }
    v
}

fn list(kind: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = kind.to_vec();
    for c in children {
        data.extend(c);
    }
    chunk(b"LIST", &data)
}

fn idta(kind: u16, id: u32) -> Vec<u8> {
    let mut d = vec![0u8; 20];
    d[0..2].copy_from_slice(&kind.to_be_bytes());
    d[16..20].copy_from_slice(&id.to_be_bytes());
    chunk(b"idta", &d)
}

/// A folder (bin) holding `items`.
fn folder(id: u32, name: &str, items: &[Vec<u8>]) -> Vec<u8> {
    list(b"Item", &[idta(1, id), chunk(b"Utf8", name.as_bytes()), list(b"Sfdr", items)])
}

/// A footage item: `kind` is the 4 letters in `sspc` (`png!`, `Soli`…), with a file when `path` is given.
fn footage(id: u32, kind: &[u8; 4], w: u32, h: u32, path: Option<&str>) -> Vec<u8> {
    let mut sspc = vec![0u8; 40];
    sspc[22..26].copy_from_slice(kind);
    sspc[30..34].copy_from_slice(&w.to_be_bytes());
    sspc[34..38].copy_from_slice(&h.to_be_bytes());
    let mut pin = vec![chunk(b"sspc", &sspc)];
    if let Some(p) = path {
        pin.push(list(
            b"Als2",
            &[chunk(b"alas", format!(r#"{{"fullpath":"{p}","target_is_folder":false}}"#).as_bytes())],
        ));
    }
    list(b"Item", &[idta(7, id), chunk(b"Utf8", b""), list(b"Pin ", &pin)])
}

/// A Render Queue with one item rendering comp `comp` through an output module.
fn render_queue(comp: u32) -> Vec<u8> {
    let mut lhd3 = vec![0u8; 52];
    lhd3[8..12].copy_from_slice(&1u32.to_be_bytes());
    lhd3[16..20].copy_from_slice(&64u32.to_be_bytes());
    let mut ldat = vec![0u8; 64];
    ldat[8..12].copy_from_slice(&comp.to_be_bytes());
    let om = list(
        b"LOm ",
        &[
            chunk(b"Utf8", b"{}"),
            list(b"Als2", &[chunk(b"alas", br#"{"fullpath":"/p/05 Pre-Renders","target_is_folder":true}"#)]),
            chunk(b"Utf8", b"H.264 - Match Render Settings - 15 Mbps"),
            chunk(b"Utf8", b"[compName].[fileextension]"),
        ],
    );
    list(b"LRdr", &[list(b"list", &[chunk(b"lhd3", &lhd3), chunk(b"ldat", &ldat)]), list(b"LItm", &[om])])
}

/// A layer whose source is item `source` (0 for a text or shape layer).
fn layer(source: u32) -> Vec<u8> {
    let mut ldta = vec![0u8; 128];
    ldta[40..44].copy_from_slice(&source.to_be_bytes());
    list(b"Layr", &[chunk(b"ldta", &ldta)])
}

#[allow(clippy::too_many_arguments)]
fn comp_item(id: u32, name: &str, w: u16, h: u16, step: u32, scale: u32, length: u32, layers: &[Vec<u8>]) -> Vec<u8> {
    let mut cdta = vec![0u8; 204];
    cdta[4..8].copy_from_slice(&step.to_be_bytes());
    cdta[8..12].copy_from_slice(&scale.to_be_bytes());
    cdta[44..48].copy_from_slice(&length.to_be_bytes());
    cdta[48..52].copy_from_slice(&scale.to_be_bytes());
    cdta[140..142].copy_from_slice(&w.to_be_bytes());
    cdta[142..144].copy_from_slice(&h.to_be_bytes());
    let mut parts = vec![idta(4, id), chunk(b"Utf8", name.as_bytes()), chunk(b"cdta", &cdta)];
    parts.extend(layers.iter().cloned());
    list(b"Item", &parts)
}

/// The head of a 27.1 build 45 file; a 30 fps comp holding a 29.97 fps precomp and a solid, in bins; an unused image;
/// a queued render; two effects; a text document with fonts; and an XMP packet with the given document ids.
pub(crate) fn sample(doc: &str, original: &str, derived_from: Option<&str>) -> Vec<u8> {
    let mut head = vec![0u8; 20];
    head[0..4].copy_from_slice(&[0x00, 0x62, 0x00, 0x07]);
    head[4..8].copy_from_slice(&[0x0f, 0x98, 0x84, 0x2d]);
    let effects = list(
        b"EfdG",
        &[
            list(b"EfDf", &[chunk(b"tdmn", b"ADBE Gaussian Blur 2\0\0\0")]),
            list(b"EfDf", &[chunk(b"tdmn", b"CC Bend It\0")]),
        ],
    );
    let mut doc_bytes = b"<< /0 << /99 /CoolTypeFont /0 << /0 (\xfe\xff".to_vec();
    doc_bytes.extend("Inter-Medium".encode_utf16().flat_map(|u| u.to_be_bytes()));
    doc_bytes.extend(b") >> >> /0 << /99 /CoolTypeFont /0 << /0 (\xfe\xff");
    doc_bytes.extend("MyriadPro-Regular".encode_utf16().flat_map(|u| u.to_be_bytes()));
    doc_bytes.extend(b") >>");
    let mut btdk = b"btdk".to_vec();
    btdk.extend(&doc_bytes);
    let text = list(b"Item", &[list(b"Layr", &[chunk(b"LIST", &btdk)])]);
    let mut body = b"Egg!".to_vec();
    for c in [
        chunk(b"head", &head),
        list(
            b"Fold",
            &[
                // The main comp shows the matte (a precomp), a solid and a text layer. The logo is imported but unused.
                folder(
                    30,
                    "01 Comps",
                    &[
                        comp_item(1, "Main Comp", 1920, 1080, 1024, 30720, 921600, &[layer(9), layer(21), layer(0)]),
                        folder(31, "Pre", &[comp_item(9, "Matte", 3840, 2160, 1001, 30000, 43043, &[])]),
                    ],
                ),
                folder(
                    32,
                    "02 Assets",
                    &[
                        footage(20, b"png!", 2550, 1091, Some("/p/02 Assets/logo.png")),
                        footage(21, b"Soli", 3840, 2160, None),
                    ],
                ),
                text,
            ],
        ),
        effects,
        render_queue(1),
    ] {
        body.extend(c);
    }
    let mut file = b"RIFX".to_vec();
    file.extend((body.len() as u32).to_be_bytes());
    file.extend(body);
    let derived = derived_from
        .map(|d| format!("<xmpMM:DerivedFrom rdf:parseType=\"Resource\"><stRef:instanceID>{d}</stRef:instanceID></xmpMM:DerivedFrom>"))
        .unwrap_or_default();
    file.extend(
        format!(
            "<x:xmpmeta><xmp:CreatorTool>Adobe After Effects (Beta) (Macintosh)</xmp:CreatorTool>\
             <xmp:CreateDate>2026-11-14T23:17:14+05:30</xmp:CreateDate><xmp:ModifyDate>2026-11-14T23:26:46+05:30</xmp:ModifyDate>\
             <xmpMM:InstanceID>iid:{doc}-last</xmpMM:InstanceID><xmpMM:DocumentID>{doc}</xmpMM:DocumentID>\
             <xmpMM:OriginalDocumentID>{original}</xmpMM:OriginalDocumentID>\
             <xmpMM:History><rdf:Seq><rdf:li><stEvt:instanceID>iid:{doc}-1</stEvt:instanceID></rdf:li></rdf:Seq></xmpMM:History>{derived}</x:xmpmeta>"
        )
        .as_bytes(),
    );
    file
}
