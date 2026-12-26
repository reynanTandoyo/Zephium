//! Browser-owned video presentation; never evaluate privileged gestures in the page world.
use std::rc::Rc;
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::HSTRING;
use wry::WebViewExtWindows;

/// How a script sent through [`automatic_pip_reporting`] ended (T-933).
pub(crate) enum ScriptRun {
    /// The document changed before the script could be sent.
    Stale,
    /// A step failed: no frame, no world, or the script threw.
    Failed,
    /// The script ran; its value, when it had one.
    Answer(Option<serde_json::Value>),
}

pub(crate) fn automatic_pip(view: &wry::WebView, script: String, current: Rc<dyn Fn() -> bool>) {
    automatic_pip_reporting(view, script, current, Rc::new(|_| {}));
}

/// Runs `script` as the browser's own gesture in its isolated world and calls
/// `report` exactly once, with how the run ended.
pub(crate) fn automatic_pip_reporting(
    view: &wry::WebView,
    script: String,
    current: Rc<dyn Fn() -> bool>,
    report: Rc<dyn Fn(ScriptRun)>,
) {
    run_isolated(view.webview(), script, current, report);
}

/// The same for a caller that keeps the page itself and not its view.
pub(super) fn run_isolated(
    core: ICoreWebView2,
    script: String,
    current: Rc<dyn Fn() -> bool>,
    report: Rc<dyn Fn(ScriptRun)>,
) {
    let next = core.clone();
    let first_report = report.clone();
    call(
        &core,
        "Page.getFrameTree",
        serde_json::json!({}),
        move |response| {
            if !current() {
                first_report(ScriptRun::Stale);
                return;
            }
            let Some(frame) = response
                .as_ref()
                .and_then(|value| value.pointer("/frameTree/frame/id"))
                .and_then(|value| value.as_str())
            else {
                first_report(ScriptRun::Failed);
                return;
            };
            let last = next.clone();
            let second_report = first_report.clone();
            call(
                &next,
                "Page.createIsolatedWorld",
                serde_json::json!({
                    "frameId": frame, "worldName": "zephium-automatic-video-pip",
                }),
                move |response| {
                    if !current() {
                        second_report(ScriptRun::Stale);
                        return;
                    }
                    let Some(context) = response
                        .as_ref()
                        .and_then(|value| value.get("executionContextId"))
                        .and_then(|value| value.as_i64())
                        .filter(|id| *id > 0)
                    else {
                        second_report(ScriptRun::Failed);
                        return;
                    };
                    call(
                        &last,
                        "Runtime.evaluate",
                        serde_json::json!({
                            "expression": script, "contextId": context,
                            "userGesture": true, "awaitPromise": true, "returnByValue": true,
                        }),
                        move |response| second_report(evaluated(response)),
                    );
                },
            );
        },
    );
}

/// The run a `Runtime.evaluate` response stands for.
fn evaluated(response: Option<serde_json::Value>) -> ScriptRun {
    match response {
        Some(value) if value.get("exceptionDetails").is_none() => {
            ScriptRun::Answer(value.pointer("/result/value").cloned())
        }
        _ => ScriptRun::Failed,
    }
}

pub(super) fn call(
    core: &ICoreWebView2,
    method: &str,
    parameters: serde_json::Value,
    done: impl FnOnce(Option<serde_json::Value>) + 'static,
) {
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, response| {
            done(
                status
                    .is_ok()
                    .then(|| serde_json::from_str(&response).ok())
                    .flatten(),
            );
            Ok(())
        }));
    // A failed or stale request simply leaves inline playback untouched.
    let _ = unsafe {
        core.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(parameters.to_string()),
            &handler,
        )
    };
}
