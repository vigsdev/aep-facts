//! Which files belong to the same project, and which one each was saved from, from the XMP document ids.
//!
//! After Effects gives every new project a document id. "Save As" makes a new document id but keeps the first one as
//! `original_document_id`, and records the save it came from in `derived_from`. Auto-saves work the same way. So
//! file names don't matter: renamed or copied files still link up.

use crate::AepInfo;

/// The document family a file belongs to: every "Save As" copy keeps the first document's id.
pub fn family(info: &AepInfo) -> Option<&str> {
    info.original_document_id.as_deref().or(info.document_id.as_deref())
}

/// Whether two files started as the same document (one was saved from the other, directly or not).
pub fn same_family(a: &AepInfo, b: &AepInfo) -> bool {
    matches!((family(a), family(b)), (Some(x), Some(y)) if x == y)
}

/// Which of `candidates` the file `info` was saved from, as an index into `candidates`: the one whose history holds
/// the save it was derived from, else the family's first document. Leave `info` itself out of `candidates`.
pub fn saved_from(info: &AepInfo, candidates: &[&AepInfo]) -> Option<usize> {
    if let Some(from) = info.derived_from.as_deref()
        && let Some(i) = candidates.iter().position(|o| o.saves.iter().any(|s| s == from))
    {
        return Some(i);
    }
    candidates.iter().position(|o| {
        o.document_id.is_some() && o.document_id == info.original_document_id && o.document_id != info.document_id
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, sample::sample};

    #[test]
    fn versions_and_auto_saves_link_up() {
        let v1 = parse(&sample("did:a", "did:a", None)).unwrap();
        let v2 = parse(&sample("did:b", "did:a", Some("iid:did:a-1"))).unwrap();
        let auto = parse(&sample("did:c", "did:a", Some("iid:did:b-1"))).unwrap();
        let template = parse(&sample("did:t", "did:t", None)).unwrap();

        assert_eq!(saved_from(&v2, &[&template, &v1]), Some(1));
        assert_eq!(saved_from(&auto, &[&v1, &v2]), Some(1), "an auto-save links to the version it was saved from");
        assert_eq!(saved_from(&v1, &[&v2, &template]), None, "the first document wasn't saved from anything");
        assert!(same_family(&v1, &auto));
        assert!(!same_family(&v1, &template));
        assert_eq!(family(&v2), Some("did:a"));
    }
}
