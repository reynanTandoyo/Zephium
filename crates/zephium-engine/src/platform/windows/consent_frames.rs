//! Fork (T-1486): the frames of a page, for the script that refuses a cookie
//! banner drawn in a frame of its own.
//!
//! WebView2 runs a script in a frame of any site only through the frame
//! object it names when the frame is made, so the view keeps those of its
//! page: the address each one went to and whether its document is there.
//! Nothing runs in a frame before the host asks for it, and a frame gets no
//! channel back: the host reads one bounded string per call.
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2ExecuteScriptCompletedHandler, ICoreWebView2ExecuteScriptCompletedHandler_Impl,
    ICoreWebView2Frame2, ICoreWebView2_4,
};
use webview2_com::{
    FrameCreatedEventHandler, FrameDOMContentLoadedEventHandler, FrameDestroyedEventHandler,
    FrameNavigationStartingEventHandler,
};
use windows_core::{Interface, HRESULT, HSTRING, PCWSTR, PWSTR};
use wry::WebViewExtWindows;

use super::{take_pwstr_bounded, PAGE_URL_UTF16_LIMIT, PAGE_URL_UTF8_LIMIT};

/// Frames one page may keep here. A page with more has its later ones left
/// out.
const MAX_FRAMES: usize = 64;
/// The longest answer read, in UTF-16 units: one word in quotes.
const MAX_ANSWER_UNITS: usize = 64;

thread_local! {
    static NEXT_KEY: Cell<u64> = const { Cell::new(1) };
}

/// What happened to a frame, named by its key. Keys are never used twice,
/// not even by another view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameEvent {
    /// A web document is there.
    Ready(u64),
    /// The frame is gone, or goes to another document.
    Left(u64),
}

struct Entry {
    key: u64,
    frame: ICoreWebView2Frame2,
    address: Option<String>,
    ready: bool,
    /// A script was started in the present document.
    asked: bool,
}

type Entries = Rc<RefCell<Vec<Entry>>>;

/// The frames of one view, watched until the view goes.
pub(crate) struct ConsentFrames {
    core: ICoreWebView2_4,
    token: i64,
    entries: Entries,
}

impl Drop for ConsentFrames {
    fn drop(&mut self) {
        // SAFETY: the exact registration on the STA-owned core.
        let _ = unsafe { self.core.remove_FrameCreated(self.token) };
    }
}

fn change<T>(entries: &Entries, key: u64, apply: impl FnOnce(&mut Entry) -> T) -> Option<T> {
    entries
        .try_borrow_mut()
        .ok()?
        .iter_mut()
        .find(|entry| entry.key == key)
        .map(apply)
}

fn is_web(address: &str) -> bool {
    address.starts_with("https://") || address.starts_with("http://")
}

impl ConsentFrames {
    /// `None` when this WebView2 runtime has no frame objects; banners in
    /// frames then stay.
    pub(crate) fn install(
        view: &wry::WebView,
        report: impl Fn(FrameEvent) + Clone + 'static,
    ) -> Option<Self> {
        let core = view.webview().cast::<ICoreWebView2_4>().ok()?;
        let entries = Entries::default();
        // The handlers hold the list weakly: the list holds the frames, and
        // a frame holds its handlers.
        let list = Rc::downgrade(&entries);
        let handler = FrameCreatedEventHandler::create(Box::new(move |_, args| {
            let (Some(entries), Some(args)) = (list.upgrade(), args) else {
                return Ok(());
            };
            if entries.borrow().len() >= MAX_FRAMES {
                return Ok(());
            }
            // SAFETY: callback-scoped event arguments on the UI thread.
            let frame = unsafe { args.Frame()? }.cast::<ICoreWebView2Frame2>()?;
            let key = NEXT_KEY.with(|next| next.replace(next.get().wrapping_add(1)));
            watch(&frame, key, &entries, &report)?;
            entries.borrow_mut().push(Entry {
                key,
                frame,
                address: None,
                ready: false,
                asked: false,
            });
            Ok(())
        }));
        let mut token = 0_i64;
        // SAFETY: STA-owned core; the registration is removed on drop.
        unsafe { core.add_FrameCreated(&handler, &mut token) }.ok()?;
        Some(Self {
            core,
            token,
            entries,
        })
    }

    /// The frames whose web document is there and got no script yet.
    pub(crate) fn waiting(&self) -> Vec<u64> {
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.ready && !entry.asked)
            .map(|entry| entry.key)
            .collect()
    }

    /// Where the document of a frame that is ready came from.
    pub(crate) fn address(&self, key: u64) -> Option<String> {
        self.entries
            .borrow()
            .iter()
            .find(|entry| entry.key == key && entry.ready)
            .and_then(|entry| entry.address.clone())
    }

    /// Starts `script` in the document of `key`, if it is still the one from
    /// `address`. One script per document.
    pub(crate) fn start(&self, key: u64, address: &str, script: &str) -> bool {
        let fresh = change(&self.entries, key, |entry| {
            let fresh = entry.ready && !entry.asked && entry.address.as_deref() == Some(address);
            entry.asked |= fresh;
            fresh
        });
        fresh == Some(true) && self.run(key, script, |_| {})
    }

    /// Runs `script` in the present document of `key`. `done` gets the string
    /// it answered at once, or `None`.
    pub(crate) fn run(
        &self,
        key: u64,
        script: &str,
        done: impl FnOnce(Option<String>) + 'static,
    ) -> bool {
        let Some(frame) = self
            .entries
            .borrow()
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.frame.clone())
        else {
            return false;
        };
        let handler: ICoreWebView2ExecuteScriptCompletedHandler = Answer {
            done: RefCell::new(Some(Box::new(done))),
        }
        .into();
        // SAFETY: a frame object of this UI thread; the runtime copies the
        // script and keeps the handler until it has answered.
        unsafe { frame.ExecuteScript(&HSTRING::from(script), &handler) }.is_ok()
    }
}

/// Follows one frame: where it goes, when its document is there, its end.
fn watch(
    frame: &ICoreWebView2Frame2,
    key: u64,
    entries: &Entries,
    report: &(impl Fn(FrameEvent) + Clone + 'static),
) -> windows_core::Result<()> {
    let mut token = 0_i64;

    let (list, tell) = (Rc::downgrade(entries), report.clone());
    let starting = FrameNavigationStartingEventHandler::create(Box::new(move |_, args| {
        let (Some(entries), Some(args)) = (list.upgrade(), args) else {
            return Ok(());
        };
        let mut uri = PWSTR::null();
        // SAFETY: callback-scoped arguments; the bounded helper frees the
        // string exactly once.
        let received = unsafe { args.Uri(&mut uri) };
        let uri = take_pwstr_bounded(uri, PAGE_URL_UTF16_LIMIT, PAGE_URL_UTF8_LIMIT);
        let address = received.ok().and(uri).filter(|address| is_web(address));
        let left = change(&entries, key, |entry| {
            entry.address = address;
            entry.ready = false;
            std::mem::take(&mut entry.asked)
        });
        if left == Some(true) {
            tell(FrameEvent::Left(key));
        }
        Ok(())
    }));
    // SAFETY: a live frame of this UI thread; the frame owns its handlers.
    unsafe { frame.add_NavigationStarting(&starting, &mut token)? };

    let (list, tell) = (Rc::downgrade(entries), report.clone());
    let loaded = FrameDOMContentLoadedEventHandler::create(Box::new(move |_, _| {
        let ready = list.upgrade().and_then(|entries| {
            change(&entries, key, |entry| {
                entry.ready = entry.address.is_some();
                entry.ready
            })
        });
        if ready == Some(true) {
            tell(FrameEvent::Ready(key));
        }
        Ok(())
    }));
    // SAFETY: as above.
    unsafe { frame.add_DOMContentLoaded(&loaded, &mut token)? };

    let (list, tell) = (Rc::downgrade(entries), report.clone());
    let destroyed = FrameDestroyedEventHandler::create(Box::new(move |_, _| {
        let Some(entries) = list.upgrade() else {
            return Ok(());
        };
        let gone = entries.try_borrow_mut().ok().and_then(|mut entries| {
            let index = entries.iter().position(|entry| entry.key == key)?;
            Some(entries.swap_remove(index))
        });
        if gone.is_some_and(|entry| entry.asked) {
            tell(FrameEvent::Left(key));
        }
        Ok(())
    }));
    // SAFETY: as above.
    unsafe { frame.add_Destroyed(&destroyed, &mut token)? };
    Ok(())
}

type Done = Box<dyn FnOnce(Option<String>)>;

#[windows_core::implement(ICoreWebView2ExecuteScriptCompletedHandler)]
struct Answer {
    done: RefCell<Option<Done>>,
}

impl ICoreWebView2ExecuteScriptCompletedHandler_Impl for Answer_Impl {
    fn Invoke(&self, status: HRESULT, answer: &PCWSTR) -> windows_core::Result<()> {
        if let Some(done) = self.done.borrow_mut().take() {
            done(status.is_ok().then(|| short_string(answer)).flatten());
        }
        Ok(())
    }
}

/// The JSON string WebView2 hands over, when it is one short string.
fn short_string(answer: &PCWSTR) -> Option<String> {
    let pointer = answer.as_ptr();
    if pointer.is_null() {
        return None;
    }
    let length = (0..=MAX_ANSWER_UNITS).find(|&index| {
        // SAFETY: a callback-scoped string that ends with a zero; the scan
        // stops there or at the limit.
        unsafe { pointer.add(index).read() == 0 }
    })?;
    // SAFETY: the scan read these units.
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    serde_json::from_str(&String::from_utf16(units).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(answer: &str) -> Option<String> {
        let text = HSTRING::from(answer);
        short_string(&PCWSTR(text.as_ptr()))
    }

    #[test]
    fn only_one_short_string_is_read() {
        assert_eq!(read("\"refused\"").as_deref(), Some("refused"));
        assert_eq!(read("\"\"").as_deref(), Some(""));
        for other in ["", "null", "{}", "1", "[\"refused\"]", "refused"] {
            assert_eq!(read(other), None, "{other}");
        }
        assert_eq!(read(&format!("\"{}\"", "a".repeat(4096))), None);
        assert_eq!(short_string(&PCWSTR::null()), None);
    }

    #[test]
    fn only_web_frames_count() {
        assert!(is_web("https://cdn.privacy-mgmt.com/index.html"));
        assert!(is_web("http://frame.example/"));
        for other in ["about:blank", "about:srcdoc", "data:text/html,x", ""] {
            assert!(!is_web(other), "{other}");
        }
    }
}
