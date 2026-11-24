//! The XMP packet at the end of the file: which program saved it, when, and the document ids.

use crate::AepInfo;
use crate::container::find;

fn find_last(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// The text between `<tag>` and `</tag>`.
fn tag<'a>(xmp: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = xmp.find(&open)? + open.len();
    let end = xmp[start..].find('<')? + start;
    Some(xmp[start..end].trim()).filter(|s| !s.is_empty())
}

pub(crate) fn read(bytes: &[u8], info: &mut AepInfo) {
    let Some(start) = find_last(bytes, b"<x:xmpmeta") else { return };
    let Some(len) = find(&bytes[start..], b"</x:xmpmeta>") else { return };
    let Ok(xmp) = std::str::from_utf8(&bytes[start..start + len]) else { return };
    if let Some(tool) = tag(xmp, "xmp:CreatorTool") {
        info.beta = tool.contains("(Beta)");
        info.platform = if tool.contains("Macintosh") {
            Some("Mac".into())
        } else if tool.contains("Windows") {
            Some("Windows".into())
        } else {
            None
        };
    }
    info.created_at = tag(xmp, "xmp:CreateDate").map(str::to_string);
    info.saved_at = tag(xmp, "xmp:ModifyDate").map(str::to_string);
    info.document_id = tag(xmp, "xmpMM:DocumentID").map(str::to_string);
    info.original_document_id = tag(xmp, "xmpMM:OriginalDocumentID").map(str::to_string);
    if let Some(derived) = xmp.find("<xmpMM:DerivedFrom") {
        info.derived_from = tag(&xmp[derived..], "stRef:instanceID").map(str::to_string);
    }
    let mut rest = xmp;
    while let Some(i) = rest.find("<stEvt:instanceID>") {
        if let Some(id) = tag(&rest[i..], "stEvt:instanceID") {
            info.saves.push(id.to_string());
        }
        rest = &rest[i + 18..];
    }
    if let Some(own) = tag(xmp, "xmpMM:InstanceID")
        && !info.saves.iter().any(|s| s == own)
    {
        info.saves.push(own.to_string());
    }
}
