//! Read-only facts from Adobe After Effects project files (`.aep`), without After Effects.
//!
//! [`parse`] takes the file's bytes and returns an [`AepInfo`]: the After Effects version that saved it, when, the
//! document ids that tie a file to the one it was saved from, and the comps, footage, effects and fonts it uses.
//! [`compare`] says what changed between two files, [`summary`] gives a project's main format, and [`lineage`]
//! works out which file was saved from which.
//!
//! Nothing here writes, runs or opens anything: it reads bytes. The format isn't documented by Adobe; what is read
//! was worked out from real projects and checked against what After Effects reports through scripting. Anything that
//! doesn't look as expected is skipped, so a future After Effects that moves things gives back less, never something
//! wrong.
//!
//! Layout: a RIFX container (big-endian `id, size, data` chunks; `LIST` chunks hold a 4-letter kind and children)
//! whose form type is `Egg!`, followed by an XMP packet.
//! - `head`: the version that saved the file, as bit fields (see [`version_of`]).
//! - `LIST:Item`: every project item. `idta` gives its kind (1 folder, 4 composition, 7 footage) and id, `Utf8` its
//!   name, `cdta` a composition's size, frame duration and duration. A comp's `LIST:Layr` children are its layers;
//!   each layer's `ldta` holds the id of its source item at byte 40 (0 for text, shape and camera layers). A folder
//!   item keeps its contents in a `LIST:Sfdr`. A footage item's `LIST:Pin ` holds `sspc` (its kind, like `Soli` for
//!   a solid, at byte 22, then width and height) and the file's `alas`.
//! - `LIST:LRdr`: the Render Queue. `list` > `lhd3` says how many items there are and how big each is; each item in
//!   `ldat` starts its comp id at byte 8. Each `LIST:LItm` has an output module (`LOm `) with template and file name.
//! - `alas`: a JSON object with a file's `fullpath` (footage, or a render queue output folder under `LRdr`).
//! - `LIST:EfDf` > `tdmn`: the match name of every effect the project uses.
//! - Text documents (`LIST:btdk`, whose body is text, not chunks) name their fonts as
//!   `/CoolTypeFont /0 << /0 (<UTF-16 name>)`.
//! - XMP: which program saved it, when, and the document ids that link a file to the one it was saved from.

mod compare;
mod container;
pub mod lineage;
mod summary;
#[cfg(feature = "wasm")]
mod wasm;
mod xmp;

pub use compare::{VersionDiff, compare};
pub use container::version_of;
pub use summary::{ProjectSummary, summary};

use serde::Serialize;
use std::fmt;
use std::path::Path;

/// Files bigger than this are not read by [`read_file`] (the reader holds the whole file in memory).
pub const MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// Fonts the text engine records in every project whether or not a layer uses them.
const TEXT_ENGINE_DEFAULTS: &[&str] = &["AdobeInvisFont", "Myriad-Roman", "MyriadPro-Regular"];

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AepComp {
    /// The id After Effects uses for the composition (the same one scripts see as `CompItem.id`).
    pub id: u32,
    pub name: String,
    /// The bins it sits in, like "01 Comps/Main" ("" at the top of the Project panel).
    pub folder: String,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f64,
    /// Seconds.
    pub duration: f64,
    /// How many layers it has.
    pub layers: u32,
    /// How many layers in other comps use it. 0 means it's top-level, where final renders usually are; a precomp
    /// is used at least once. The same count After Effects shows as "used in".
    pub used_in: u32,
}

/// What a footage item is.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FootageKind {
    /// Points at a file on disk.
    File,
    Solid,
    /// Neither: a placeholder or something this reader doesn't know.
    Other,
}

/// A footage item in the Project panel: a file, a solid or a placeholder.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AepFootage {
    pub id: u32,
    /// Its name in the Project panel. For files that weren't renamed, the file name.
    pub name: Option<String>,
    pub kind: FootageKind,
    /// The file's full path as After Effects saved it.
    pub path: Option<String>,
    /// The bins it sits in, like "02 Assets/01 Images".
    pub folder: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// How many layers use it. 0 means it's imported but not used in any comp.
    pub used_in: u32,
}

/// One item in the Render Queue.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RenderQueueItem {
    pub comp_id: u32,
    pub comp_name: Option<String>,
    /// The output module template, like "H.264 - Match Render Settings - 15 Mbps".
    pub output_template: Option<String>,
    /// The output file name or pattern, like "[compName].[fileextension]".
    pub output_file: Option<String>,
    pub output_folder: Option<String>,
}

impl AepComp {
    /// Not used inside any other comp.
    pub fn is_top_level(&self) -> bool {
        self.used_in == 0
    }
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AepInfo {
    /// The After Effects version that saved the file, as "27.1".
    pub saved_with: Option<String>,
    pub major: Option<u32>,
    pub build: Option<u32>,
    /// Saved by a beta of After Effects.
    pub beta: bool,
    /// "Mac" or "Windows", from the program that saved it.
    pub platform: Option<String>,
    /// ISO 8601 times written into the file by After Effects (they survive copying, unlike file dates).
    pub created_at: Option<String>,
    pub saved_at: Option<String>,
    /// This file's own document id.
    pub document_id: Option<String>,
    /// The document the whole family started from: every "Save As" copy keeps it.
    pub original_document_id: Option<String>,
    /// The save this file was made from ("saved to new location"), when it was.
    pub derived_from: Option<String>,
    /// Every save recorded in this file's history (its own and its ancestors' in-file saves).
    pub saves: Vec<String>,
    pub comps: Vec<AepComp>,
    /// Every footage item: files, solids and placeholders, with where they sit and how often they're used.
    pub footage_items: Vec<AepFootage>,
    /// Absolute paths of every footage file, as After Effects saved them (the same files as `footage_items`, plus
    /// any the project refers to elsewhere).
    pub footage: Vec<String>,
    /// Match names of every effect used, e.g. "ADBE Gaussian Blur 2" or "CC Particle Systems II".
    pub effects: Vec<String>,
    /// PostScript names of the fonts text layers use.
    pub fonts: Vec<String>,
    /// The Render Queue, in order.
    pub render_queue: Vec<RenderQueueItem>,
    /// Render queue output folders.
    pub render_outputs: Vec<String>,
}

#[derive(Debug)]
pub enum Error {
    /// Not a binary After Effects project (`.aepx` XML projects are not read).
    NotAnAep,
    /// Bigger than [`MAX_BYTES`].
    TooBig(u64),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotAnAep => f.write_str("That is not an After Effects project file."),
            Error::TooBig(n) => write!(f, "That project file is too big to read here ({n} bytes)."),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// Read an `.aep` held in memory. A cut-off or damaged file gives back whatever could be read; only a file that
/// isn't an After Effects project at all is an error.
pub fn parse(bytes: &[u8]) -> Result<AepInfo, Error> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFX" || &bytes[8..12] != b"Egg!" {
        return Err(Error::NotAnAep);
    }
    let mut info = container::read(bytes);
    info.fonts.retain(|f| !TEXT_ENGINE_DEFAULTS.contains(&f.as_str()));
    xmp::read(bytes, &mut info);
    Ok(info)
}

/// Read an `.aep` from disk. The file is only opened for reading.
pub fn read_file(path: impl AsRef<Path>) -> Result<AepInfo, Error> {
    let path = path.as_ref();
    let len = std::fs::metadata(path)?.len();
    if len > MAX_BYTES {
        return Err(Error::TooBig(len));
    }
    parse(&std::fs::read(path)?)
}

/// The last part of a path, whichever separator the system that saved it used.
pub(crate) fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

#[cfg(test)]
pub(crate) mod sample;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::sample;

    #[test]
    fn reads_version_comps_footage_effects_fonts_and_lineage() {
        let info = parse(&sample("did:b", "did:a", Some("iid:did:a-1"))).unwrap();
        assert_eq!((info.saved_with.as_deref(), info.build), (Some("27.1"), Some(45)));
        assert!(info.beta);
        assert_eq!(info.platform.as_deref(), Some("Mac"));
        assert_eq!(info.saved_at.as_deref(), Some("2026-11-14T23:26:46+05:30"));
        assert_eq!(info.comps.len(), 2);
        assert_eq!(
            (info.comps[0].id, info.comps[0].name.as_str(), info.comps[0].width, info.comps[0].height),
            (1, "Main Comp", 1920, 1080)
        );
        assert_eq!((info.comps[0].frame_rate, info.comps[0].duration), (30.0, 30.0));
        assert!((info.comps[1].frame_rate - 29.97).abs() < 0.001);
        // The main comp has three layers and nothing uses it; the matte sits inside it once.
        assert_eq!((info.comps[0].layers, info.comps[0].used_in, info.comps[0].is_top_level()), (3, 0, true));
        assert_eq!((info.comps[1].layers, info.comps[1].used_in, info.comps[1].is_top_level()), (0, 1, false));
        assert_eq!((info.comps[0].folder.as_str(), info.comps[1].folder.as_str()), ("01 Comps", "01 Comps/Pre"));
        // Footage: the image is in its bin but unused; the solid is used once.
        let logo = &info.footage_items[0];
        assert_eq!(
            (logo.name.as_deref(), logo.kind, logo.path.as_deref()),
            (Some("logo.png"), FootageKind::File, Some("/p/02 Assets/logo.png"))
        );
        assert_eq!(
            (logo.folder.as_str(), logo.width, logo.height, logo.used_in),
            ("02 Assets", Some(2550), Some(1091), 0)
        );
        let solid = &info.footage_items[1];
        assert_eq!(
            (solid.kind, solid.name.as_deref(), solid.path.as_deref(), solid.used_in),
            (FootageKind::Solid, None, None, 1)
        );
        // The Render Queue: the main comp, through an H.264 output module.
        assert_eq!(
            info.render_queue,
            [RenderQueueItem {
                comp_id: 1,
                comp_name: Some("Main Comp".into()),
                output_template: Some("H.264 - Match Render Settings - 15 Mbps".into()),
                output_file: Some("[compName].[fileextension]".into()),
                output_folder: Some("/p/05 Pre-Renders".into()),
            }]
        );
        assert_eq!(info.footage, ["/p/02 Assets/logo.png"]);
        assert_eq!(info.render_outputs, ["/p/05 Pre-Renders"]);
        assert_eq!(info.effects, ["ADBE Gaussian Blur 2", "CC Bend It"]);
        assert_eq!(info.fonts, ["Inter-Medium"], "text-engine defaults are left out");
        assert_eq!((info.document_id.as_deref(), info.original_document_id.as_deref()), (Some("did:b"), Some("did:a")));
        assert_eq!(info.derived_from.as_deref(), Some("iid:did:a-1"));
        assert_eq!(info.saves, ["iid:did:b-1", "iid:did:b-last"]);
    }

    #[test]
    fn refuses_other_files_and_survives_damage() {
        assert!(matches!(parse(b"not an aep"), Err(Error::NotAnAep)));
        let mut damaged = sample("d", "d", None);
        damaged.truncate(300);
        // A cut-off file still reads what is there and never panics.
        let info = parse(&damaged).unwrap();
        assert_eq!(info.saved_with.as_deref(), Some("27.1"));
    }

    #[test]
    fn file_names_from_either_system() {
        assert_eq!(file_name("/Users/me/logo.png"), "logo.png");
        assert_eq!(file_name(r"C:\Projects\logo.png"), "logo.png");
    }

    /// `AEP=/path/to/a/copy.aep cargo test real_file -- --ignored --nocapture` prints what a real file holds. Use a
    /// copy: the file is only read, but a copy keeps the original out of it entirely.
    #[test]
    #[ignore]
    fn real_file() {
        let path = std::env::var("AEP").expect("set AEP to a copy of an .aep");
        let info = read_file(&path).unwrap();
        println!(
            "{} build {:?} beta {} comps {} footage {} effects {} fonts {:?}",
            info.saved_with.clone().unwrap_or_default(),
            info.build,
            info.beta,
            info.comps.len(),
            info.footage.len(),
            info.effects.len(),
            info.fonts
        );
    }
}
