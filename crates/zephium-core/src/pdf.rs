//! Fork (T-812): PDF documents that Zephium's own reader shows in place of
//! the engine's built-in viewer. The bytes are untrusted page content: they
//! are bounded here, checked for the PDF signature, and never interpreted by
//! Rust beyond that.

use std::fmt;
use std::sync::Arc;

/// Largest PDF the reader takes from a page or a file: 128 MiB. WebView2
/// hands no response body above about 123 MB to the host, so a larger web PDF
/// stays in the engine's own viewer.
pub const MAX_PDF_BYTES: usize = 128 * 1024 * 1024;

/// How far into the bytes the `%PDF-` signature may start. Readers accept a
/// little leading junk (a byte-order mark, a stray line) before it.
const SIGNATURE_WINDOW: usize = 1024;

/// The bytes of one PDF, shared without copying between the engine, the
/// shell and the reader. Its `Debug` names only the length, so a document is
/// never written to a log.
#[derive(Clone, PartialEq, Eq)]
pub struct PdfBytes(Arc<[u8]>);

impl PdfBytes {
    /// Admits `bytes` when they are a bounded PDF: not empty, at most
    /// [`MAX_PDF_BYTES`], with the `%PDF-` signature near the start.
    pub fn new(bytes: Vec<u8>) -> Option<Self> {
        looks_like_pdf(&bytes).then(|| Self(Arc::from(bytes)))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn shared(&self) -> Arc<[u8]> {
        self.0.clone()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for PdfBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PdfBytes({} bytes)", self.0.len())
    }
}

/// Whether `bytes` are a bounded PDF: within [`MAX_PDF_BYTES`] and carrying
/// the `%PDF-` signature in their first KiB.
pub fn looks_like_pdf(bytes: &[u8]) -> bool {
    if bytes.len() < 5 || bytes.len() > MAX_PDF_BYTES {
        return false;
    }
    let window = &bytes[..bytes.len().min(SIGNATURE_WINDOW)];
    window.windows(5).any(|candidate| candidate == b"%PDF-")
}

/// Whether a response's `Content-Type` value names a PDF: `application/pdf`
/// (or the old `application/x-pdf`), whatever its parameters and case.
pub fn is_pdf_content_type(value: &str) -> bool {
    let essence = value.split(';').next().unwrap_or_default().trim();
    essence.eq_ignore_ascii_case("application/pdf")
        || essence.eq_ignore_ascii_case("application/x-pdf")
}

/// A response's declared length, when it states one that is larger than the
/// reader takes; such a body is not read at all.
pub fn declared_length_exceeds_cap(content_length: Option<&str>) -> bool {
    content_length
        .and_then(|value| value.trim().parse::<u64>().ok())
        .is_some_and(|length| length > MAX_PDF_BYTES as u64)
}

/// A file name for a web PDF: the last path segment of `url` when it is a
/// plain name, else `document.pdf`. At most 128 characters, never a path.
pub fn file_name_for(url: &url::Url) -> String {
    let segment = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .map(|segment| {
            percent_decode(segment)
                .chars()
                .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '\0'))
                .take(128)
                .collect::<String>()
        })
        .map(|name| name.trim().trim_matches('.').to_owned())
        .unwrap_or_default();
    if segment.is_empty() {
        return "document.pdf".to_owned();
    }
    if segment.to_ascii_lowercase().ends_with(".pdf") {
        segment
    } else {
        let mut name: String = segment.chars().take(124).collect();
        name.push_str(".pdf");
        name
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_is_admitted_and_its_debug_hides_the_bytes() {
        let bytes = PdfBytes::new(b"%PDF-1.7\nsecret".to_vec()).expect("a pdf");
        assert_eq!(bytes.len(), 15);
        assert_eq!(format!("{bytes:?}"), "PdfBytes(15 bytes)");
    }

    #[test]
    fn non_pdf_empty_and_oversize_bytes_are_refused() {
        assert!(PdfBytes::new(Vec::new()).is_none());
        assert!(PdfBytes::new(b"<html>%PDF".to_vec()).is_none());
        assert!(PdfBytes::new(b"PK\x03\x04zip".to_vec()).is_none());
        let mut late = vec![b' '; SIGNATURE_WINDOW];
        late.extend_from_slice(b"%PDF-1.4");
        assert!(!looks_like_pdf(&late));
        let mut huge = b"%PDF-1.7\n".to_vec();
        huge.resize(MAX_PDF_BYTES + 1, b'0');
        assert!(!looks_like_pdf(&huge));
    }

    #[test]
    fn a_little_leading_junk_is_accepted() {
        assert!(looks_like_pdf(b"\xEF\xBB\xBF%PDF-1.5\n"));
        assert!(looks_like_pdf(b"\r\n%PDF-2.0"));
    }

    #[test]
    fn content_types_are_read_by_essence() {
        assert!(is_pdf_content_type("application/pdf"));
        assert!(is_pdf_content_type("Application/PDF; charset=binary"));
        assert!(is_pdf_content_type(" application/x-pdf "));
        assert!(!is_pdf_content_type("application/octet-stream"));
        assert!(!is_pdf_content_type("text/html"));
        assert!(!is_pdf_content_type("application/pdfx"));
    }

    #[test]
    fn an_oversize_declared_length_is_known_before_reading() {
        assert!(declared_length_exceeds_cap(Some("999999999999")));
        assert!(!declared_length_exceeds_cap(Some("1024")));
        assert!(!declared_length_exceeds_cap(Some("nonsense")));
        assert!(!declared_length_exceeds_cap(None));
    }

    #[test]
    fn file_names_come_from_the_last_segment() {
        let name = |url: &str| file_name_for(&url::Url::parse(url).unwrap());
        assert_eq!(
            name("https://a.example/docs/Report%202026.pdf?x=1"),
            "Report 2026.pdf"
        );
        assert_eq!(name("https://a.example/download"), "download.pdf");
        assert_eq!(name("https://a.example/"), "document.pdf");
        assert_eq!(name("https://a.example/a%2Fb%5Cc.PDF"), "abc.PDF");
        assert_eq!(name("https://a.example/..."), "document.pdf");
    }
}
