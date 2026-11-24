//! The browser build (feature `wasm`): the same reader for JavaScript, through `wasm-bindgen`.
//!
//! Every function takes the file's bytes (a `Uint8Array`) and returns plain JavaScript objects with the same
//! camelCase fields as the Rust types, with `null` for missing values. Files are never read from disk here: the page
//! reads the dropped file and passes its bytes in.

use crate::{AepInfo, Error, lineage};
use serde::Serialize;
use wasm_bindgen::prelude::*;

fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    // Plain objects and `null` (not Maps and `undefined`), so the result can go straight into JSON.stringify.
    value.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| JsError::new(&e.to_string()))
}

fn read(bytes: &[u8]) -> Result<AepInfo, JsError> {
    crate::parse(bytes).map_err(|e: Error| JsError::new(&e.to_string()))
}

/// Everything in the project: `{ info, summary }`, where `info` is `AepInfo` and `summary` its main format
/// (`null` when it has no comps). Throws when the bytes aren't an After Effects project.
#[wasm_bindgen]
pub fn inspect(bytes: &[u8]) -> Result<JsValue, JsError> {
    #[derive(Serialize)]
    struct Out {
        info: AepInfo,
        summary: Option<crate::ProjectSummary>,
    }
    let info = read(bytes)?;
    let summary = crate::summary(&info, &[]);
    to_js(&Out { info, summary })
}

/// What changed from `older` to `newer`: `{ changes, sameProject, savedFromOlder }`. Throws when either isn't an
/// After Effects project.
#[wasm_bindgen]
pub fn compare(older: &[u8], newer: &[u8]) -> Result<JsValue, JsError> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Out {
        changes: crate::VersionDiff,
        same_project: bool,
        saved_from_older: bool,
    }
    let (a, b) = (read(older)?, read(newer)?);
    to_js(&Out {
        changes: crate::compare(&a, &b),
        same_project: lineage::same_family(&a, &b),
        saved_from_older: lineage::saved_from(&b, &[&a]).is_some(),
    })
}

/// The version of aep-facts in this build, like "0.1.0".
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
