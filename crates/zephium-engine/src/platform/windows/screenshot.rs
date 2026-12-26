use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::json;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use wry::WebViewExtWindows;

use super::automatic_pip::{call, run_isolated, ScriptRun};
use crate::screenshot::{
    join_pieces, place_script, restore_script, validate_png_bytes, PiecePlace, PiecePlan,
    MAX_SCREENSHOT_PNG_BYTES, MEASURE_SCRIPT,
};

type Done = Box<dyn FnOnce(Option<Vec<u8>>) + Send>;

/// One capture's answer. Whoever takes it first gives it: the capture itself
/// or its time limit, so every request is answered exactly once.
#[derive(Clone)]
struct Answer(Arc<Mutex<Option<Done>>>);

impl Answer {
    fn new(
        kind: &'static str,
        limit: Duration,
        done: impl FnOnce(Option<Vec<u8>>) + Send + 'static,
    ) -> Self {
        let answer = Self(Arc::new(Mutex::new(Some(Box::new(done)))));
        let late = answer.clone();
        std::thread::spawn(move || {
            std::thread::sleep(limit);
            if late.open() {
                crate::diagnostics::note(format_args!("screenshot: {kind} gave no answer in time"));
                late.give(None);
            }
        });
        answer
    }

    fn open(&self) -> bool {
        self.0.lock().is_ok_and(|slot| slot.is_some())
    }

    fn give(&self, png: Option<Vec<u8>>) {
        let done = self.0.lock().ok().and_then(|mut slot| slot.take());
        if let Some(done) = done {
            done(png);
        }
    }
}

const VISIBLE_LIMIT: Duration = Duration::from_secs(8);
/// The frame waits a little longer than this (screenshot-store.svelte.ts).
const FULL_LIMIT: Duration = Duration::from_secs(20);

pub(crate) fn capture_visible(
    view: &wry::WebView,
    done: impl FnOnce(Option<Vec<u8>>) + Send + 'static,
) {
    let answer = Answer::new("visible", VISIBLE_LIMIT, done);
    plain(&view.webview(), answer);
}

/// What the page shows right now.
fn plain(core: &ICoreWebView2, answer: Answer) {
    call(
        core,
        "Page.captureScreenshot",
        json!({ "format": "png" }),
        move |response| answer.give(response.as_ref().and_then(decode_cdp_screenshot_png)),
    );
}

/// The whole page, piece by piece (fork T-1246). The page is given a tall
/// viewport, scrolled from piece to piece and captured as it stands there:
/// `captureBeyondViewport` took over a minute for every piece of a very long
/// page. Afterwards the page has its own size and place again.
struct Pieces {
    core: ICoreWebView2,
    current: Rc<dyn Fn() -> bool>,
    plan: PiecePlan,
    pieces: RefCell<Vec<(u32, Vec<u8>)>>,
    started: Instant,
    answer: Answer,
}

pub(crate) fn capture_full_page(
    view: &wry::WebView,
    current: Rc<dyn Fn() -> bool>,
    done: impl FnOnce(Option<Vec<u8>>) + Send + 'static,
) {
    let answer = Answer::new("full", FULL_LIMIT, done);
    let core = view.webview();
    let next = core.clone();
    run(&core, MEASURE_SCRIPT, current.clone(), move |value| {
        let Some(plan) = value.as_ref().and_then(PiecePlan::read) else {
            // The page says nothing usable about its size: what is visible.
            return plain(&next, answer);
        };
        if plan.single() {
            return plain(&next, answer);
        }
        let pieces = Rc::new(Pieces {
            core: next.clone(),
            current,
            plan,
            pieces: RefCell::default(),
            started: Instant::now(),
            answer,
        });
        call(
            &next,
            "Emulation.setScrollbarsHidden",
            json!({ "hidden": true }),
            |_| {},
        );
        let size = json!({
            "width": 0, "height": plan.piece, "deviceScaleFactor": plan.scale, "mobile": false,
        });
        call(
            &next,
            "Emulation.setDeviceMetricsOverride",
            size,
            move |response| {
                if response.is_some() {
                    advance(pieces, 0);
                } else {
                    finish(&pieces, false);
                }
            },
        );
    });
}

/// Runs one of the fixed scripts in the browser's own world of the page.
fn run(
    core: &ICoreWebView2,
    script: impl Into<String>,
    current: Rc<dyn Fn() -> bool>,
    done: impl FnOnce(Option<serde_json::Value>) + 'static,
) {
    let done = Cell::new(Some(done));
    run_isolated(
        core.clone(),
        script.into(),
        current,
        Rc::new(move |run| {
            if let Some(done) = done.take() {
                done(match run {
                    ScriptRun::Answer(value) => value,
                    ScriptRun::Stale | ScriptRun::Failed => None,
                });
            }
        }),
    );
}

/// Scrolls to piece `index`, takes it and goes on to the next.
fn advance(state: Rc<Pieces>, index: u32) {
    if !state.answer.open() {
        return finish(&state, false);
    }
    let script = place_script(index * state.plan.piece, index);
    let current = state.current.clone();
    let core = state.core.clone();
    run(&core, script, current, move |value| {
        let Some(place) = value.as_ref().and_then(PiecePlace::read) else {
            return finish(&state, false);
        };
        let core = state.core.clone();
        let format = json!({ "format": "png" });
        call(&core, "Page.captureScreenshot", format, move |response| {
            let Some(png) = response.as_ref().and_then(decode_cdp_screenshot_png) else {
                return finish(&state, false);
            };
            state.pieces.borrow_mut().push((place.top, png));
            if place.last(state.plan.piece) || index + 1 >= state.plan.most() {
                finish(&state, true);
            } else {
                advance(state, index + 1);
            }
        });
    });
}

/// Gives the page back as it was, then joins the pieces off the main thread.
fn finish(state: &Pieces, complete: bool) {
    call(
        &state.core,
        "Emulation.clearDeviceMetricsOverride",
        json!({}),
        |_| {},
    );
    call(
        &state.core,
        "Emulation.setScrollbarsHidden",
        json!({ "hidden": false }),
        |_| {},
    );
    let script = restore_script(state.plan.left, state.plan.top);
    run(&state.core, script, state.current.clone(), |_| {});
    let pieces = state.pieces.take();
    let (answer, scale) = (state.answer.clone(), state.plan.scale);
    let (count, taken) = (pieces.len(), state.started.elapsed().as_millis());
    if !complete {
        crate::diagnostics::note(format_args!(
            "screenshot: full stopped pieces={count} ms={taken}"
        ));
        return answer.give(None);
    }
    std::thread::spawn(move || {
        let joined = join_pieces(pieces, scale);
        crate::diagnostics::note(format_args!(
            "screenshot: full pieces={count} scale={scale:.2} captured_ms={taken} ok={}",
            joined.is_ok()
        ));
        answer.give(joined.ok());
    });
}

fn decode_cdp_screenshot_png(response: &serde_json::Value) -> Option<Vec<u8>> {
    let data = response.get("data")?.as_str()?;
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
