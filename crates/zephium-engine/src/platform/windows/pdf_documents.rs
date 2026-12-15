//! Fork (T-812): the PDF a tab's main frame navigated to, for Zephium's own
//! reader in place of WebView2's built-in viewer.
//!
//! WebView2 reports each response the view receives. When the response for
//! the main frame's current navigation says it is a PDF, the document is read
//! again through the view's own network stack (DevTools
//! `Network.loadNetworkResource` for the main frame, normally answered from
//! the cache the navigation just filled), so a signed-in document keeps the
//! site's cookies and the person's proxy. The navigation's own body cannot be
//! used: WebView2's PDF viewer takes it over and leaves only a placeholder
//! page. The body is bounded and checked for the PDF signature before it
//! leaves; a navigation that moved on meanwhile drops it. A PDF the reader
//! cannot take (too large, sent as a download, partial, unreadable) stays in
//! WebView2's viewer.

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2HttpResponseHeaders, ICoreWebView2_2,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, WebResourceResponseReceivedEventHandler,
};
use windows_core::{Interface, PCWSTR, PWSTR};
use wry::WebViewExtWindows;
use zephium_core::pdf::{
    declared_length_exceeds_cap, is_pdf_content_type, PdfBytes, MAX_PDF_BYTES,
};

use super::{take_pwstr_bounded, PAGE_URL_UTF16_LIMIT, PAGE_URL_UTF8_LIMIT};

/// One read from the document's stream.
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

/// Fork (T-948, T-957): the stage's overlay pages write their closed facts
/// through the same sink, which is the native host's diagnostic log.
pub(super) fn note(fact: std::fmt::Arguments<'_>) {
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
    let handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |sender, args| {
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
        let Some(core) = sender else {
            return Ok(());
        };
        let navigation = navigation.clone();
        let deliver = deliver.clone();
        read_document(
            core,
            uri.clone(),
            Box::new(move |body| {
                let Some(body) = body else {
                    return;
                };
                let read = body.len();
                let Some(bytes) = PdfBytes::new(body) else {
                    note(format_args!("pdf: body is not a PDF bytes={read}"));
                    return;
                };
                if navigation().is_some_and(|(after, _)| after == before) {
                    note(format_args!("pdf: document taken bytes={read}"));
                    deliver(uri, bytes);
                } else {
                    note(format_args!(
                        "pdf: navigation moved on before the body was read"
                    ));
                }
            }),
        );
        Ok(())
    }));
    let mut token = 0_i64;
    // SAFETY: STA-owned core; the handler captures no COM object of the view
    // and is removed before the controller drops.
    unsafe { core.add_WebResourceResponseReceived(&handler, &mut token) }.ok()?;
    Some(PdfObserver { core, token })
}

type Body = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// Reads the document at `uri` again through the view's own network stack
/// (DevTools `Network.loadNetworkResource` for the main frame), so the
/// request carries the page's cookies, proxy and cache. WebView2's PDF
/// viewer takes over the navigation's own response body, which then holds
/// only the viewer's placeholder page, so `GetContent` cannot be used.
/// `done` gets the bounded body, or `None` after noting why it failed.
fn read_document(core: ICoreWebView2, uri: String, done: Body) {
    let frames = core.clone();
    devtools(
        &core,
        "Page.getFrameTree",
        serde_json::json!({}),
        move |tree| {
            let frame = tree
                .as_ref()
                .and_then(|tree| tree.pointer("/frameTree/frame"));
            let Some(frame_id) = frame.and_then(|f| f.get("id")).and_then(|id| id.as_str()) else {
                note(format_args!("pdf: main frame not found"));
                return done(None);
            };
            let parameters = serde_json::json!({
                "frameId": frame_id,
                "url": uri,
                "options": { "disableCache": false, "includeCredentials": true },
            });
            let reader = frames.clone();
            devtools(
                &frames,
                "Network.loadNetworkResource",
                parameters,
                move |loaded| {
                    let resource = loaded.as_ref().and_then(|loaded| loaded.get("resource"));
                    let status = resource
                        .and_then(|r| r.get("httpStatusCode"))
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    let stream = resource
                        .filter(|r| {
                            r.get("success").and_then(serde_json::Value::as_bool) == Some(true)
                        })
                        .and_then(|r| r.get("stream"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned);
                    match stream {
                        Some(stream) if matches!(status, 200 | 203) => {
                            read_stream(reader, stream, Vec::new(), done);
                        }
                        Some(stream) => {
                            note(format_args!("pdf: second read refused status={status}"));
                            close_stream(&reader, &stream);
                            done(None);
                        }
                        None => {
                            note(format_args!("pdf: second read failed status={status}"));
                            done(None);
                        }
                    }
                },
            );
        },
    );
}

/// Reads `stream` to its end in chunks, never past [`MAX_PDF_BYTES`].
fn read_stream(core: ICoreWebView2, stream: String, mut body: Vec<u8>, done: Body) {
    let next = core.clone();
    let parameters = serde_json::json!({ "handle": stream, "size": CHUNK });
    devtools(&core, "IO.read", parameters, move |chunk| {
        let Some(chunk) = chunk else {
            note(format_args!("pdf: body read failed"));
            close_stream(&next, &stream);
            return done(None);
        };
        let data = chunk
            .get("data")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let base64 = chunk
            .get("base64Encoded")
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        let bytes = if base64 {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD.decode(data).ok()
        } else {
            Some(data.as_bytes().to_vec())
        };
        let Some(bytes) = bytes.filter(|bytes| body.len() + bytes.len() <= MAX_PDF_BYTES) else {
            note(format_args!("pdf: body unreadable or too large"));
            close_stream(&next, &stream);
            return done(None);
        };
        if body.try_reserve(bytes.len()).is_err() {
            close_stream(&next, &stream);
            return done(None);
        }
        body.extend_from_slice(&bytes);
        if chunk.get("eof").and_then(serde_json::Value::as_bool) == Some(true) || bytes.is_empty() {
            close_stream(&next, &stream);
            return done((!body.is_empty()).then_some(body));
        }
        read_stream(next, stream, body, done);
    });
}

fn close_stream(core: &ICoreWebView2, stream: &str) {
    devtools(
        core,
        "IO.close",
        serde_json::json!({ "handle": stream }),
        |_| {},
    );
}

/// One DevTools call on the view's thread; `then` gets the parsed result,
/// or `None` when the call failed or could not be started.
fn devtools(
    core: &ICoreWebView2,
    method: &str,
    parameters: serde_json::Value,
    then: impl FnOnce(Option<serde_json::Value>) + 'static,
) {
    let then = std::rc::Rc::new(std::cell::RefCell::new(Some(
        Box::new(then) as Box<dyn FnOnce(Option<serde_json::Value>)>
    )));
    let answer = then.clone();
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, response| {
            let value = status
                .ok()
                .and_then(|_| serde_json::from_str::<serde_json::Value>(&response).ok());
            if let Some(then) = answer.borrow_mut().take() {
                then(value);
            }
            Ok(())
        }));
    let method = windows_core::HSTRING::from(method);
    let parameters = windows_core::HSTRING::from(parameters.to_string());
    // SAFETY: STA-owned core on its own thread; COM keeps the completion
    // handler alive until it has run.
    let started = unsafe { core.CallDevToolsProtocolMethod(&method, &parameters, &handler) };
    if started.is_err() {
        if let Some(then) = then.borrow_mut().take() {
            then(None);
        }
    }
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
