//! Pure, bounded IMAP `BODYSTRUCTURE` tree walker (T-644).
//!
//! Server-supplied `BODYSTRUCTURE` trees are untrusted input. Both nesting depth
//! and total part count are capped so oversized or pathological structures
//! truncate cleanly without stack overflow or unbounded allocation.

use async_imap::imap_proto::types::{
    BodyContentCommon, BodyContentSinglePart, BodyParams, BodyStructure, ContentEncoding,
};

use crate::limits::MAX_PARTS;

/// Maximum `BODYSTRUCTURE` nesting depth walked before truncating.
pub const MAX_BODYSTRUCTURE_DEPTH: usize = 16;

/// Maximum byte length retained for a part filename or parameter string.
const MAX_PARAM_BYTES: usize = 255;

/// Classification of a leaf MIME part extracted from `BODYSTRUCTURE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// `text/plain` body part (not marked `Content-Disposition: attachment`).
    TextPlain,
    /// `text/html` body part (not marked `Content-Disposition: attachment`).
    TextHtml,
    /// `text/calendar` iCalendar invitation or update part.
    TextCalendar,
    /// Explicit attachment or binary/non-text file part.
    Attachment,
    /// Any other leaf part (e.g., inline image without attachment disposition).
    Other,
}

/// Content-Transfer-Encoding of a MIME part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferEncoding {
    /// `7bit`
    SevenBit,
    /// `8bit`
    EightBit,
    /// `binary`
    Binary,
    /// `base64`
    Base64,
    /// `quoted-printable`
    QuotedPrintable,
    /// Any other unrecognized encoding token.
    Other(String),
}

impl From<&ContentEncoding<'_>> for TransferEncoding {
    fn from(enc: &ContentEncoding<'_>) -> Self {
        match enc {
            ContentEncoding::SevenBit => Self::SevenBit,
            ContentEncoding::EightBit => Self::EightBit,
            ContentEncoding::Binary => Self::Binary,
            ContentEncoding::Base64 => Self::Base64,
            ContentEncoding::QuotedPrintable => Self::QuotedPrintable,
            ContentEncoding::Other(s) => Self::Other(bound_text(s)),
        }
    }
}

/// Metadata for one leaf MIME part in an IMAP `BODYSTRUCTURE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyPart {
    /// IMAP `BODY[section]` section specifier (e.g., `"1"`, `"1.2"`, `"2"`).
    pub section: String,
    /// Classified part role.
    pub kind: PartKind,
    /// Lowercased `type/subtype` string (e.g., `"text/plain"`).
    pub content_type: String,
    /// Sanitized filename from `Content-Disposition` or `Content-Type` `name`.
    pub filename: Option<String>,
    /// Lowercased `charset` parameter if present.
    pub charset: Option<String>,
    /// Declared transfer encoding.
    pub encoding: TransferEncoding,
    /// Encoded size in octets reported by the server.
    pub octets: u32,
    /// `Content-ID` header value if present.
    pub content_id: Option<String>,
}

/// Result of walking an IMAP `BODYSTRUCTURE` tree.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BodyStructureParts {
    /// Extracted leaf parts in traversal order.
    pub parts: Vec<BodyPart>,
    /// `true` when [`MAX_BODYSTRUCTURE_DEPTH`] or [`MAX_PARTS`] stopped traversal.
    pub truncated: bool,
}

impl BodyStructureParts {
    /// Returns the first `text/plain` part, if any.
    pub fn text_plain(&self) -> Option<&BodyPart> {
        self.parts.iter().find(|p| p.kind == PartKind::TextPlain)
    }

    /// Returns the first `text/html` part, if any.
    pub fn text_html(&self) -> Option<&BodyPart> {
        self.parts.iter().find(|p| p.kind == PartKind::TextHtml)
    }

    /// Iterates over all `text/calendar` parts.
    pub fn calendar_parts(&self) -> impl Iterator<Item = &BodyPart> {
        self.parts
            .iter()
            .filter(|p| p.kind == PartKind::TextCalendar)
    }

    /// Iterates over all attachment parts.
    pub fn attachments(&self) -> impl Iterator<Item = &BodyPart> {
        self.parts.iter().filter(|p| p.kind == PartKind::Attachment)
    }
}

/// Walks `root` with bounded depth ([`MAX_BODYSTRUCTURE_DEPTH`]) and part count
/// ([`MAX_PARTS`]) and returns the extracted MIME leaf parts.
pub fn extract_parts(root: &BodyStructure<'_>) -> BodyStructureParts {
    let mut out = BodyStructureParts::default();
    walk(root, "", 0, &mut out);
    out
}

fn walk(node: &BodyStructure<'_>, prefix: &str, depth: usize, out: &mut BodyStructureParts) {
    if depth > MAX_BODYSTRUCTURE_DEPTH || out.parts.len() >= MAX_PARTS {
        out.truncated = true;
        return;
    }

    match node {
        BodyStructure::Multipart { bodies, .. } => {
            for (idx, child) in bodies.iter().enumerate() {
                if out.parts.len() >= MAX_PARTS {
                    out.truncated = true;
                    break;
                }
                let part_num = idx + 1;
                let next_prefix = if prefix.is_empty() {
                    part_num.to_string()
                } else {
                    format!("{prefix}.{part_num}")
                };
                walk(child, &next_prefix, depth + 1, out);
            }
        }
        BodyStructure::Text { common, other, .. } | BodyStructure::Basic { common, other, .. } => {
            let section = if prefix.is_empty() {
                "1".to_string()
            } else {
                prefix.to_string()
            };
            out.parts.push(build_part(section, common, other));
        }
        BodyStructure::Message {
            common,
            other,
            body,
            ..
        } => {
            let section = if prefix.is_empty() {
                "1".to_string()
            } else {
                prefix.to_string()
            };
            if is_attachment_disposition(common) {
                out.parts.push(build_part(section, common, other));
            } else {
                match body.as_ref() {
                    BodyStructure::Multipart { .. } => walk(body, &section, depth + 1, out),
                    _ => {
                        let nested = format!("{section}.1");
                        walk(body, &nested, depth + 1, out);
                    }
                }
            }
        }
    }
}

fn build_part(
    section: String,
    common: &BodyContentCommon<'_>,
    other: &BodyContentSinglePart<'_>,
) -> BodyPart {
    let ty = bound_text(&common.ty.ty).to_ascii_lowercase();
    let subtype = bound_text(&common.ty.subtype).to_ascii_lowercase();
    let content_type = format!("{ty}/{subtype}");
    let is_attachment = is_attachment_disposition(common);
    let filename = extract_filename(common);
    let charset = find_param(&common.ty.params, "charset").map(|s| s.to_ascii_lowercase());
    let content_id = other
        .id
        .as_deref()
        .map(bound_text)
        .filter(|s| !s.is_empty());

    let kind = match (ty.as_str(), subtype.as_str(), is_attachment) {
        ("text", "calendar", _) => PartKind::TextCalendar,
        ("text", "plain", false) => PartKind::TextPlain,
        ("text", "html", false) => PartKind::TextHtml,
        (_, _, true) => PartKind::Attachment,
        (t, _, false) if t != "text" && filename.is_some() => PartKind::Attachment,
        ("application", _, false) => PartKind::Attachment,
        _ => PartKind::Other,
    };

    BodyPart {
        section,
        kind,
        content_type,
        filename,
        charset,
        encoding: TransferEncoding::from(&other.transfer_encoding),
        octets: other.octets,
        content_id,
    }
}

fn is_attachment_disposition(common: &BodyContentCommon<'_>) -> bool {
    common
        .disposition
        .as_ref()
        .is_some_and(|d| d.ty.eq_ignore_ascii_case("attachment"))
}

fn extract_filename(common: &BodyContentCommon<'_>) -> Option<String> {
    let raw = common
        .disposition
        .as_ref()
        .and_then(|d| find_param(&d.params, "filename"))
        .or_else(|| find_param(&common.ty.params, "name"))?;
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
        .take(MAX_PARAM_BYTES)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn find_param<'a>(params: &'a BodyParams<'a>, key: &str) -> Option<String> {
    params.as_ref().and_then(|pairs| {
        pairs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| bound_text(v))
    })
}

fn bound_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(MAX_PARAM_BYTES)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use async_imap::imap_proto::types::{
        BodyContentCommon, BodyContentSinglePart, BodyStructure, ContentDisposition,
        ContentEncoding, ContentType,
    };

    use super::*;

    type TestParams<'a> = Option<Vec<(Cow<'a, str>, Cow<'a, str>)>>;

    fn common<'a>(
        ty: &'a str,
        subtype: &'a str,
        params: TestParams<'a>,
        disposition: Option<(&'a str, TestParams<'a>)>,
    ) -> BodyContentCommon<'a> {
        BodyContentCommon {
            ty: ContentType {
                ty: Cow::Borrowed(ty),
                subtype: Cow::Borrowed(subtype),
                params,
            },
            disposition: disposition.map(|(dty, dparams)| ContentDisposition {
                ty: Cow::Borrowed(dty),
                params: dparams,
            }),
            language: None,
            location: None,
        }
    }

    fn single(enc: ContentEncoding<'_>, octets: u32) -> BodyContentSinglePart<'_> {
        BodyContentSinglePart {
            id: None,
            md5: None,
            description: None,
            transfer_encoding: enc,
            octets,
        }
    }

    fn text_part<'a>(subtype: &'a str, octets: u32) -> BodyStructure<'a> {
        BodyStructure::Text {
            common: common(
                "TEXT",
                subtype,
                Some(vec![(Cow::Borrowed("CHARSET"), Cow::Borrowed("UTF-8"))]),
                None,
            ),
            other: single(ContentEncoding::QuotedPrintable, octets),
            lines: 10,
            extension: None,
        }
    }

    #[test]
    fn simple_single_part_text_plain() {
        let bs = text_part("PLAIN", 128);
        let res = extract_parts(&bs);
        assert!(!res.truncated);
        assert_eq!(res.parts.len(), 1);
        let p = res.text_plain().expect("text/plain");
        assert_eq!(p.section, "1");
        assert_eq!(p.content_type, "text/plain");
        assert_eq!(p.charset.as_deref(), Some("utf-8"));
        assert_eq!(p.encoding, TransferEncoding::QuotedPrintable);
        assert_eq!(p.octets, 128);
    }

    #[test]
    fn multipart_alternative_sections() {
        let bs = BodyStructure::Multipart {
            common: common("MULTIPART", "ALTERNATIVE", None, None),
            bodies: vec![text_part("PLAIN", 100), text_part("HTML", 400)],
            extension: None,
        };
        let res = extract_parts(&bs);
        assert!(!res.truncated);
        assert_eq!(res.text_plain().map(|p| p.section.as_str()), Some("1"));
        assert_eq!(res.text_html().map(|p| p.section.as_str()), Some("2"));
    }

    #[test]
    fn multipart_mixed_with_nested_alternative_attachment_and_calendar() {
        let alt = BodyStructure::Multipart {
            common: common("multipart", "alternative", None, None),
            bodies: vec![text_part("plain", 50), text_part("html", 200)],
            extension: None,
        };
        let pdf = BodyStructure::Basic {
            common: common(
                "application",
                "pdf",
                None,
                Some((
                    "attachment",
                    Some(vec![(
                        Cow::Borrowed("filename"),
                        Cow::Borrowed("../evil/report.pdf"),
                    )]),
                )),
            ),
            other: single(ContentEncoding::Base64, 4096),
            extension: None,
        };
        let cal = BodyStructure::Text {
            common: common("text", "calendar", None, None),
            other: single(ContentEncoding::EightBit, 512),
            lines: 20,
            extension: None,
        };
        let bs = BodyStructure::Multipart {
            common: common("multipart", "mixed", None, None),
            bodies: vec![alt, pdf, cal],
            extension: None,
        };

        let res = extract_parts(&bs);
        assert!(!res.truncated);
        assert_eq!(res.text_plain().map(|p| p.section.as_str()), Some("1.1"));
        assert_eq!(res.text_html().map(|p| p.section.as_str()), Some("1.2"));

        let atts: Vec<_> = res.attachments().collect();
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0].section, "2");
        assert_eq!(atts[0].filename.as_deref(), Some("..evilreport.pdf"));
        assert_eq!(atts[0].encoding, TransferEncoding::Base64);
        assert_eq!(atts[0].octets, 4096);

        let cals: Vec<_> = res.calendar_parts().collect();
        assert_eq!(cals.len(), 1);
        assert_eq!(cals[0].section, "3");
    }

    #[test]
    fn deep_nesting_truncates_safely() {
        let mut node = text_part("plain", 42);
        for _ in 0..(MAX_BODYSTRUCTURE_DEPTH + 4) {
            node = BodyStructure::Multipart {
                common: common("multipart", "mixed", None, None),
                bodies: vec![node],
                extension: None,
            };
        }
        let res = extract_parts(&node);
        assert!(res.truncated);
        assert!(res.parts.is_empty());
    }

    #[test]
    fn oversized_part_count_truncates_at_max_parts() {
        let bodies = (0..(MAX_PARTS + 25))
            .map(|_| text_part("plain", 10))
            .collect();
        let bs = BodyStructure::Multipart {
            common: common("multipart", "mixed", None, None),
            bodies,
            extension: None,
        };
        let res = extract_parts(&bs);
        assert!(res.truncated);
        assert_eq!(res.parts.len(), MAX_PARTS);
    }
}
