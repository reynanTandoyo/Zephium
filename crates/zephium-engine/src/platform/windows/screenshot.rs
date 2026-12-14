use crate::screenshot::{compute_full_page_clip, validate_png_bytes, MAX_SCREENSHOT_PNG_BYTES};
use base64::Engine as _;
use std::{cell::RefCell, rc::Rc, time::Instant};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use windows_core::HSTRING;
use wry::WebViewExtWindows;
use zephium_core::ids::ItemId;

pub(crate) fn capture_visible(
    view: &wry::WebView,
    id: ItemId,
    done: impl FnOnce(Option<Vec<u8>>) + 'static,
) {
    let started = Instant::now();
    let pending = Rc::new(RefCell::new(Some(
        Box::new(done) as Box<dyn FnOnce(Option<Vec<u8>>)>
    )));
    let callback = pending.clone();
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, response| {
            let Some(done) = callback.borrow_mut().take() else {
                return Ok(());
            };
            let elapsed_ms = started.elapsed().as_millis();
            if result.is_err() {
                eprintln!("engine: screenshot visible id={id} bytes=0 ms={elapsed_ms} ok=false");
                done(None);
                return Ok(());
            }
            let decoded = decode_cdp_screenshot_png(&response);
            let bytes_len = decoded.as_ref().map_or(0, Vec::len);
            let ok = decoded.is_some();
            eprintln!(
                "engine: screenshot visible id={id} bytes={bytes_len} ms={elapsed_ms} ok={ok}"
            );
            done(decoded);
            Ok(())
        }));
    let method = HSTRING::from("Page.captureScreenshot");
    let params = HSTRING::from(r#"{"format":"png"}"#);
    let dispatched = unsafe {
        view.webview()
            .CallDevToolsProtocolMethod(&method, &params, &handler)
    };
    if dispatched.is_err() {
        if let Some(done) = pending.borrow_mut().take() {
            eprintln!(
                "engine: screenshot visible id={id} bytes=0 ms={} ok=false",
                started.elapsed().as_millis()
            );
            done(None);
        }
    }
}

pub(crate) fn capture_full_page(
    view: &wry::WebView,
    id: ItemId,
    done: impl FnOnce(Option<Vec<u8>>) + 'static,
) {
    let started = Instant::now();
    let webview = view.webview();
    let pending = Rc::new(RefCell::new(Some(
        Box::new(done) as Box<dyn FnOnce(Option<Vec<u8>>)>
    )));
    let webview_for_capture = webview.clone();
    let pending_for_metrics = pending.clone();

    let metrics_handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, response| {
            let params = build_full_page_params(result.is_ok().then_some(response.as_str()));
            let method = HSTRING::from("Page.captureScreenshot");
            let params_hstring = HSTRING::from(params);
            let pending_for_capture = pending_for_metrics.clone();
            let capture_handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |cap_result, cap_response| {
                    let Some(done) = pending_for_capture.borrow_mut().take() else {
                        return Ok(());
                    };
                    let elapsed_ms = started.elapsed().as_millis();
                    if cap_result.is_err() {
                        eprintln!(
                            "engine: screenshot full id={id} bytes=0 ms={elapsed_ms} ok=false"
                        );
                        done(None);
                        return Ok(());
                    }
                    let decoded = decode_cdp_screenshot_png(&cap_response);
                    let bytes_len = decoded.as_ref().map_or(0, Vec::len);
                    let ok = decoded.is_some();
                    eprintln!(
                        "engine: screenshot full id={id} bytes={bytes_len} ms={elapsed_ms} ok={ok}"
                    );
                    done(decoded);
                    Ok(())
                },
            ));
            let dispatched = unsafe {
                webview_for_capture.CallDevToolsProtocolMethod(
                    &method,
                    &params_hstring,
                    &capture_handler,
                )
            };
            if dispatched.is_err() {
                if let Some(done) = pending_for_metrics.borrow_mut().take() {
                    eprintln!(
                        "engine: screenshot full id={id} bytes=0 ms={} ok=false",
                        started.elapsed().as_millis()
                    );
                    done(None);
                }
            }
            Ok(())
        }));

    let method = HSTRING::from("Page.getLayoutMetrics");
    let params = HSTRING::from("{}");
    let dispatched =
        unsafe { webview.CallDevToolsProtocolMethod(&method, &params, &metrics_handler) };
    if dispatched.is_err() {
        if let Some(done) = pending.borrow_mut().take() {
            eprintln!(
                "engine: screenshot full id={id} bytes=0 ms={} ok=false",
                started.elapsed().as_millis()
            );
            done(None);
        }
    }
}

fn build_full_page_params(metrics_json: Option<&str>) -> String {
    if let Some(raw) = metrics_json {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
            let size = value
                .get("cssContentSize")
                .or_else(|| value.get("contentSize"));
            if let Some(size) = size {
                let width = size.get("width").and_then(serde_json::Value::as_f64);
                let height = size.get("height").and_then(serde_json::Value::as_f64);
                if let (Some(w), Some(h)) = (width, height) {
                    if let Some(clip) = compute_full_page_clip(w, h) {
                        return serde_json::json!({
                            "format": "png",
                            "captureBeyondViewport": true,
                            "clip": {
                                "x": 0,
                                "y": 0,
                                "width": clip.width,
                                "height": clip.height,
                                "scale": clip.scale,
                            }
                        })
                        .to_string();
                    }
                }
            }
        }
    }
    serde_json::json!({
        "format": "png",
        "captureBeyondViewport": true,
    })
    .to_string()
}

fn decode_cdp_screenshot_png(response_json: &str) -> Option<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_str(response_json).ok()?;
    let data = value.get("data")?.as_str()?;
    // Reject obviously oversized base64 before allocating.
    let max_b64 = (MAX_SCREENSHOT_PNG_BYTES / 3 + 2) * 4;
    if data.is_empty() || data.len() > max_b64 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    validate_png_bytes(&bytes).then_some(bytes)
}
