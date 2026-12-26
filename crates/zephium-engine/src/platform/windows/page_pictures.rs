//! Fork (T-1231): hands over the pictures a page has already loaded.
//! `Page.getResourceContent` answers from the engine's own copy of the
//! document's files and never asks a website.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use serde_json::json;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use wry::WebViewExtWindows;

use super::automatic_pip::{automatic_pip_reporting, call, ScriptRun};
use crate::page_pictures::{parse, PageItem, MAX_PICTURES_BASE64, MAX_PICTURE_BASE64, SCRIPT};

type Done = Box<dyn FnOnce(Vec<PageItem>) + Send>;

struct Collecting {
    core: ICoreWebView2,
    frame: String,
    current: Rc<dyn Fn() -> bool>,
    items: RefCell<Vec<PageItem>>,
    waiting: RefCell<VecDeque<(usize, String)>>,
    room: Cell<usize>,
    done: Cell<Option<Done>>,
}

/// Lists the page's texts and pictures and fills in the pictures' files.
/// `current` says whether the document is still the asked one; a changed one
/// answers with nothing.
pub(crate) fn page_pictures(view: &wry::WebView, current: Rc<dyn Fn() -> bool>, done: Done) {
    let core = view.webview();
    let done = Cell::new(Some(done));
    let still = current.clone();
    automatic_pip_reporting(
        view,
        SCRIPT.to_owned(),
        current,
        Rc::new(move |run| {
            let Some(done) = done.take() else {
                return;
            };
            let ScriptRun::Answer(Some(answer)) = run else {
                return done(Vec::new());
            };
            let (items, waiting) = parse(&answer);
            if waiting.is_empty() {
                return done(Vec::new());
            }
            let (next, still) = (core.clone(), still.clone());
            call(&core, "Page.getFrameTree", json!({}), move |response| {
                let Some(frame) = response
                    .as_ref()
                    .and_then(|value| value.pointer("/frameTree/frame/id"))
                    .and_then(|value| value.as_str())
                else {
                    return done(Vec::new());
                };
                let collecting = Rc::new(Collecting {
                    core: next.clone(),
                    frame: frame.to_owned(),
                    current: still,
                    items: RefCell::new(items),
                    waiting: RefCell::new(waiting.into()),
                    room: Cell::new(MAX_PICTURES_BASE64),
                    done: Cell::new(Some(done)),
                });
                // The files are only told while the page domain is on.
                call(&next, "Page.enable", json!({}), move |_| {
                    advance(collecting)
                });
            });
        }),
    );
}

/// Asks for the next picture, or ends.
fn advance(collecting: Rc<Collecting>) {
    let current = (collecting.current)();
    let next = collecting.waiting.borrow_mut().pop_front();
    let (true, Some((at, address))) = (current, next) else {
        call(&collecting.core, "Page.disable", json!({}), |_| {});
        if let Some(done) = collecting.done.take() {
            let items = collecting.items.take();
            done(if current { items } else { Vec::new() });
        }
        return;
    };
    let parameters = json!({ "frameId": collecting.frame, "url": address });
    let core = collecting.core.clone();
    call(
        &core,
        "Page.getResourceContent",
        parameters,
        move |response| {
            let content = response
                .as_ref()
                .filter(|value| value.get("base64Encoded").and_then(|v| v.as_bool()) == Some(true))
                .and_then(|value| value.get("content")?.as_str())
                .filter(|content| content.len() <= MAX_PICTURE_BASE64.min(collecting.room.get()));
            if let Some(content) = content {
                collecting.room.set(collecting.room.get() - content.len());
                if let Some(PageItem::Picture(picture)) = collecting.items.borrow_mut().get_mut(at)
                {
                    picture.base64 = Some(content.to_owned());
                }
            }
            advance(collecting);
        },
    );
}
