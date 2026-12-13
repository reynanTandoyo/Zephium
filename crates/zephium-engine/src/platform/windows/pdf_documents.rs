//! Fork (T-812): the PDF a tab's main frame navigated to, for Zephium's own
//! reader in place of WebView2's built-in viewer.
//!
//! WebView2 reports each response the view receives. When the response for
//! the main frame's current navigation says it is a PDF, its body is read
//! from the response WebView2 already holds (`GetContent`), so a signed-in
//! document keeps the site's cookies and is never fetched a second time. The
//! body is bounded and checked for the PDF signature before it leaves; a
//! navigation that moved on meanwhile drops it. A PDF the reader cannot take
//! (too large, sent as a download, partial, unreadable) stays in WebView2's
//! viewer.

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2HttpResponseHeaders, ICoreWebView2_2,
};
use webview2_com::{
    WebResourceResponseReceivedEventHandler, WebResourceResponseViewGetContentCompletedHandler,
};
use windows::Win32::System::Com::IStream;
use windows_core::{Interface, PCWSTR, PWSTR};
use wry::WebViewExtWindows;
use zephium_core::pdf::{
    declared_length_exceeds_cap, is_pdf_content_type, PdfBytes, MAX_PDF_BYTES,
};

use super::{take_pwstr_bounded, PAGE_URL_UTF16_LIMIT, PAGE_URL_UTF8_LIMIT};

/// One read from the response body.
const CHUNK: usize = 1024 * 1024;
/// Longest header value read: a content type or a length.
const HEADER_UTF16_LIMIT: usize = 256;

static DIAGNOSTICS: std::sync::OnceLock<fn(std::fmt::Arguments<'_>)> = std::sync::OnceLock::new();

/// Where the observer's closed facts go (the app's diagnostic log). Never a
/// web address or document content: only whether a PDF response was taken
/// and, if not, at which step it stayed in WebView2's viewer.
pub fn set_pdf_diagnostics(sink: fn(std::fmt::Arguments<'_>)) {
    let _ = DIAGNOSTICS.set(sink);
}

fn note(fact: std::fmt::Arguments<'_>) {
    if let Some(sink) = DIAGNOSTICS.get() {
        sink(fact);
    }
}

pub struct PdfObserver {
    core: ICoreWebView2_2,
    token: i64,
}

impl Drop for PdfObserver {
    fn drop(&mut self) {
        // SAFETY: the exact registration on the STA-owned core.
        let _ = unsafe { self.core.remove_WebResourceResponseReceived(self.token) };
    }
}

/// Reports each PDF the main frame's current navigation receives.
/// `navigation` names that navigation and its address (any phase) and is
/// asked again when the body has been read, so a PDF for a navigation since
/// replaced is dropped. `deliver` receives the address and the bytes. `None`
/// when this WebView2 runtime predates the event; PDFs then stay in
/// WebView2's own viewer.
pub fn install_pdf_observer<K: PartialEq + 'static>(
    view: &wry::WebView,
    navigation: impl Fn() -> Option<(K, String)> + Clone + 'static,
    deliver: impl Fn(String, PdfBytes) + Clone + 'static,
) -> Option<PdfObserver> {
    let core = view.webview().cast::<ICoreWebView2_2>().ok()?;
    let handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        // SAFETY: WebView2 supplied live args on the view's thread; every
        // out string is taken by `take_pwstr_bounded`, which frees it.
        let response = unsafe { args.Response()? };
        let headers = unsafe { response.Headers()? };
        let content_type = header(&headers, windows_core::w!("Content-Type"));
        if !content_type.as_deref().is_some_and(is_pdf_content_type) {
            return Ok(());
        }
        let Some((before, target)) = navigation() else {
            note(format_args!("pdf: response seen outside a navigation"));
            return Ok(());
        };
        let request = unsafe { args.Request()? };
        let mut uri = PWSTR::null();
        unsafe { request.Uri(&mut uri)? };
        let Some(uri) = take_pwstr_bounded(uri, PAGE_URL_UTF16_LIMIT, PAGE_URL_UTF8_LIMIT) else {
            return Ok(());
        };
        if !is_main_document(&uri, &target) {
            note(format_args!("pdf: response is not the tab's document"));
            return Ok(());
        }
        let mut status = 0_i32;
        unsafe { response.StatusCode(&mut status)? };
        let content_length = header(&headers, windows_core::w!("Content-Length"));
        if !admits_response(status, content_type.as_deref(), content_length.as_deref()) {
            note(format_args!(
                "pdf: response not taken status={status} declared_length={}",
                content_length.as_deref().map_or("none", |_| "set")
            ));
            return Ok(());
        }
        let navigation = navigation.clone();
        let deliver = deliver.clone();
        let done = WebResourceResponseViewGetContentCompletedHandler::create(Box::new(
            move |result, stream| {
                let Some(stream) = result.ok().and(stream) else {
                    note(format_args!("pdf: body not available from the response"));
                    return Ok(());
                };
                let Some(body) = read_bounded(&stream) else {
                    note(format_args!("pdf: body empty, unreadable or too large"));
                    return Ok(());
                };
                let read = body.len();
                let Some(bytes) = PdfBytes::new(body) else {
                    note(format_args!("pdf: body is not a PDF bytes={read}"));
                    return Ok(());
                };
                if navigation().is_some_and(|(after, _)| after == before) {
                    note(format_args!("pdf: document taken bytes={read}"));
                    deliver(uri, bytes);
                } else {
                    note(format_args!(
                        "pdf: navigation moved on before the body was read"
                    ));
                }
                Ok(())
            },
        ));
        // SAFETY: STA-owned response view; the completion captures neither
        // it nor the WebView.
        let _ = unsafe { response.GetContent(&done) };
        Ok(())
    }));
    let mut token = 0_i64;
    // SAFETY: STA-owned core; the handler captures no COM object of the view
    // and is removed before the controller drops.
    unsafe { core.add_WebResourceResponseReceived(&handler, &mut token) }.ok()?;
    Some(PdfObserver { core, token })
}

/// Whether a response for `uri` is the main frame's document for the
/// navigation to `target`: the same web address but for a fragment, which
/// is never sent.
fn is_main_document(uri: &str, target: &str) -> bool {
    let (Ok(uri), Ok(target)) = (url::Url::parse(uri), url::Url::parse(target)) else {
        return false;
    };
    zephium_core::navigation::is_allowed(&uri) && zephium_core::item::same_document(&uri, &target)
}

/// A complete PDF response whose declared length, if any, the reader takes.
/// A partial (206) body is never a whole document.
fn admits_response(status: i32, content_type: Option<&str>, content_length: Option<&str>) -> bool {
    matches!(status, 200 | 203)
        && content_type.is_some_and(is_pdf_content_type)
        && !declared_length_exceeds_cap(content_length)
}

fn header(headers: &ICoreWebView2HttpResponseHeaders, name: PCWSTR) -> Option<String> {
    let mut value = PWSTR::null();
    // SAFETY: a live headers object; an absent header is an error and leaves
    // the out pointer null.
    unsafe { headers.GetHeader(name, &mut value) }.ok()?;
    take_pwstr_bounded(value, HEADER_UTF16_LIMIT, HEADER_UTF16_LIMIT * 3)
}

/// The whole body, or nothing when it is longer than [`MAX_PDF_BYTES`] or a
/// read fails.
fn read_bounded(stream: &IStream) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = vec![0_u8; CHUNK];
    loop {
        let mut read = 0_u32;
        // SAFETY: the buffer outlives the call and `read` is initialized.
        let result =
            unsafe { stream.Read(chunk.as_mut_ptr().cast(), CHUNK as u32, Some(&mut read)) };
        if result.is_err() {
            return None;
        }
        let read = (read as usize).min(CHUNK);
        if read == 0 {
            break;
        }
        if bytes.len() + read > MAX_PDF_BYTES {
            return None;
        }
        bytes.try_reserve(read).ok()?;
        bytes.extend_from_slice(&chunk[..read]);
    }
    (!bytes.is_empty()).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_navigations_own_document_is_read() {
        let target = "https://docs.example/a/report.pdf";
        assert!(is_main_document(target, target));
        assert!(is_main_document(
            "https://docs.example/a/report.pdf",
            "https://docs.example/a/report.pdf#page=3"
        ));
        assert!(!is_main_document(
            "https://docs.example/a/other.pdf",
            target
        ));
        assert!(!is_main_document(
            "https://cdn.example/a/report.pdf",
            target
        ));
        assert!(!is_main_document(
            "file:///C:/report.pdf",
            "file:///C:/report.pdf"
        ));
        assert!(!is_main_document("not a url", target));
    }

    #[test]
    fn only_a_complete_bounded_pdf_response_is_admitted() {
        assert!(admits_response(200, Some("application/pdf"), Some("2048")));
        assert!(admits_response(200, Some("application/pdf; q=1"), None));
        assert!(!admits_response(206, Some("application/pdf"), None));
        assert!(!admits_response(302, Some("application/pdf"), None));
        assert!(!admits_response(404, Some("application/pdf"), None));
        assert!(!admits_response(200, Some("text/html"), None));
        assert!(!admits_response(
            200,
            Some("application/octet-stream"),
            None
        ));
        assert!(!admits_response(200, None, None));
        assert!(!admits_response(
            200,
            Some("application/pdf"),
            Some(&(MAX_PDF_BYTES as u64 + 1).to_string())
        ));
    }
}
