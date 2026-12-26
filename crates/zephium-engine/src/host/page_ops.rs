use zephium_core::ids::ItemId;
use zephium_core::ports::engine::{
    EngineEvent, FindRequest, HistoryEntries, HistoryRequestId, ZoomRequestId,
};

use super::scripts::{EXTRACT_HTML_JS, MAX_HTML_CHARS, MAX_HTML_RESULT_BYTES};
use super::EngineHost;

fn settled_zoom_scale(previous: f64, requested: f64, succeeded: bool) -> f64 {
    if succeeded {
        requested
    } else {
        previous
    }
}

fn devtools_flag(flag: Option<bool>) -> String {
    flag.map_or_else(|| "unknown".to_owned(), |flag| flag.to_string())
}

fn devtools_opened_line(visible: Option<bool>, suspended: Option<bool>) -> String {
    format!(
        "page devtools: opened (visible={}, suspended={})",
        devtools_flag(visible),
        devtools_flag(suspended)
    )
}

/// One diagnostics line: the app's log when the page reader's sink is built,
/// else stderr like the rest of the engine.
fn devtools_note(line: &str) {
    #[cfg(feature = "agentic-browser")]
    crate::page_reader::note(format_args!("{line}"));
    #[cfg(not(feature = "agentic-browser"))]
    eprintln!("{line}");
}

/// Whether the view must be resumed before DevTools opens on it.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn devtools_needs_resume(suspended: Option<bool>) -> bool {
    suspended == Some(true)
}

fn devtools_missing_line() -> &'static str {
    "page devtools: no view for the tab"
}

fn report_find_refusal(
    accepted: bool,
    request: Option<FindRequest>,
    report: impl FnOnce(String, u32, Option<u32>),
) {
    if !accepted {
        if let Some(request) = request {
            report(request.query, 0, None);
        }
    }
}

#[cfg(target_os = "macos")]
fn saveable_source(read: Option<(String, bool)>) -> Option<String> {
    read.and_then(|(html, truncated)| (!truncated).then_some(html))
}

impl EngineHost {
    pub(crate) fn zoom(&mut self, id: ItemId, scale: f64, request: ZoomRequestId) {
        let Some((permit, applied_scale, succeeded)) = self.views.get_mut(&id).map(|view| {
            let succeeded = view.zoom(scale).is_ok();
            let applied = settled_zoom_scale(view.applied_zoom.get(), scale, succeeded);
            view.applied_zoom.set(applied);
            (view.event_permit.clone(), applied, succeeded)
        }) else {
            return;
        };
        if !succeeded {
            eprintln!("engine: native zoom invocation failed");
        }
        permit.emit(
            &self.sink,
            EngineEvent::ZoomSettled {
                id,
                request,
                applied_scale,
                succeeded,
            },
        );
    }

    /// Reads the view's back/forward list and reports it as
    /// `EngineEvent::HistoryEntries`. A list that cannot be read is reported
    /// empty, so the caller's request never hangs.
    pub(crate) fn history_entries(&self, id: ItemId, request: HistoryRequestId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let (sink, permit) = (self.sink.clone(), view.event_permit.clone());
        let report = move |session: Option<(Vec<(String, String)>, usize)>| {
            let entries = session
                .map(|(session, current)| HistoryEntries::from_session(&session, current))
                .unwrap_or_default();
            permit.emit(
                &sink,
                EngineEvent::HistoryEntries {
                    id,
                    request,
                    entries,
                },
            );
        };
        let (sink, permit) = (self.sink.clone(), view.event_permit.clone());
        let refused = move || {
            permit.emit(
                &sink,
                EngineEvent::HistoryEntries {
                    id,
                    request,
                    entries: HistoryEntries::default(),
                },
            );
        };
        if !crate::platform::imp::history_session(view, report) {
            refused();
        }
    }

    pub(crate) fn go_to_history_entry(&self, id: ItemId, offset: i32, url: &str) {
        if let Some(view) = self.views.get(&id) {
            view.navigation.release_auth_cleanup();
            if !crate::platform::imp::go_to_history_entry(view, offset, url) {
                eprintln!("engine: history entry is no longer there");
            }
        }
    }

    pub(crate) fn extract_html(&self, id: ItemId) {
        let Some(permit) = self.views.get(&id).map(|view| view.event_permit.clone()) else {
            return;
        };
        let sink = self.sink.clone();
        self.read_html(id, move |read| {
            if let Some((html, truncated)) = read {
                permit.emit(
                    &sink,
                    EngineEvent::HtmlExtracted {
                        id,
                        html,
                        truncated,
                    },
                );
            }
        });
    }

    /// Reads the serialized document of the committed page and hands it to
    /// `done` with whether it was cut, or `None` when the page gave nothing
    /// usable. `done` never runs for a page that has since navigated.
    fn read_html(&self, id: ItemId, done: impl FnOnce(Option<(String, bool)>) + Send + 'static) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let Some(epoch) = view.navigation.current_committed() else {
            return;
        };
        let navigation = view.navigation.clone();
        let script = EXTRACT_HTML_JS.replace("__MAX__", &MAX_HTML_CHARS.to_string());
        let done = std::sync::Arc::new(std::sync::Mutex::new(Some(done)));
        let on_result = done.clone();
        let started = view.evaluate_script_with_callback(&script, move |result| {
            if !navigation.is_current(epoch) {
                return;
            }
            let read = (result.len() <= MAX_HTML_RESULT_BYTES)
                .then(|| serde_json::from_str::<String>(&result).ok())
                .flatten()
                .and_then(|value| {
                    let (truncated, html) = if let Some(html) = value.strip_prefix('0') {
                        (false, html)
                    } else {
                        (true, value.strip_prefix('1')?)
                    };
                    (html.encode_utf16().count() <= MAX_HTML_CHARS)
                        .then(|| (html.to_owned(), truncated))
                });
            if let Some(done) = on_result.lock().ok().and_then(|mut done| done.take()) {
                done(read);
            }
        });
        if started.is_err() {
            if let Some(done) = done.lock().ok().and_then(|mut done| done.take()) {
                done(None);
            }
        }
    }

    /// Saves the page through the platform's own Save As. On macOS the page's
    /// source is read first, so the panel can offer it beside the web
    /// archive; a page that gives none still saves as an archive.
    pub(crate) fn save_page(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        #[cfg(target_os = "macos")]
        {
            // The source is read beside the archive, which takes longer; the
            // panel offers it if it has arrived by then.
            let source = std::sync::Arc::new(std::sync::Mutex::new(None));
            let slot = source.clone();
            self.read_html(id, move |read| {
                if let Ok(mut slot) = slot.lock() {
                    *slot = saveable_source(read);
                }
            });
            let page = crate::platform::imp::native_webview(view);
            if !crate::platform::macos::page_save::save_page(page, source) {
                eprintln!("engine: Save As is unavailable here");
            }
        }
        #[cfg(target_os = "windows")]
        if let Err(error) = {
            use wry::WebViewExtWindows;
            view.show_save_as()
        } {
            eprintln!("engine: Save As is unavailable: {error}");
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = view;
    }

    /// Captures the visible viewport of `id` as a bounded PNG and emits
    /// `EngineEvent::Captured`.
    #[cfg(target_os = "windows")]
    pub(crate) fn capture(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let sink = self.sink.clone();
        let permit = view.event_permit.clone();
        crate::platform::windows::screenshot::capture_visible(view, move |png| {
            permit.emit(
                &sink,
                EngineEvent::Captured {
                    id,
                    full: false,
                    png: png.unwrap_or_default(),
                },
            );
        });
    }

    /// Captures the full scrollable page of `id` as a bounded PNG and emits
    /// `EngineEvent::Captured`; a page that is left meanwhile answers with none.
    #[cfg(target_os = "windows")]
    pub(crate) fn capture_full_page(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let sink = self.sink.clone();
        let permit = view.event_permit.clone();
        let navigation = view.navigation.clone();
        let committed = navigation.current_committed();
        let current = std::rc::Rc::new(move || {
            committed.is_some_and(|committed| navigation.is_current(committed))
        });
        crate::platform::windows::screenshot::capture_full_page(view, current, move |png| {
            permit.emit(
                &sink,
                EngineEvent::Captured {
                    id,
                    full: true,
                    png: png.unwrap_or_default(),
                },
            );
        });
    }

    /// Run-owned agent pages are never in `views`, so they never get the
    /// panel.
    #[cfg(target_os = "macos")]
    pub(crate) fn autofill_password(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        // A password filled into a page that is not encrypted crosses the
        // network readable: the person is asked first. The page judged is the
        // one on screen, which a provisional load has not replaced yet; one
        // that can't be read counts as unencrypted.
        let Some((epoch, resident)) = view.navigation.resident_document_snapshot() else {
            return;
        };
        view.insecure_autofill.set(None);
        if resident_unencrypted(&resident) {
            view.insecure_autofill.set(Some(epoch));
            view.event_permit
                .emit(&self.sink, EngineEvent::InsecureAutofillRequested { id });
            return;
        }
        let page = crate::platform::imp::native_webview(view);
        if !crate::platform::macos::autofill::show_passwords(&page) {
            eprintln!("engine: AutoFill has no focused field here");
        }
    }

    /// The person chose to fill a page that is not encrypted. Answering the
    /// card took the keyboard; the page gets it back, with the field it had.
    #[cfg(target_os = "macos")]
    pub(crate) fn autofill_insecure_password(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        // Only the document the warning was shown for: by now the tab may
        // have moved on to another page that was never asked about.
        let asked = view.insecure_autofill.take();
        if !fills_the_page_asked_about(asked, &view.navigation) {
            return;
        }
        let page = crate::platform::imp::native_webview(view);
        if let Some(window) = page.window() {
            window.makeFirstResponder(Some(&page));
        }
        if !crate::platform::macos::autofill::show_passwords(&page) {
            eprintln!("engine: AutoFill has no focused field here");
        }
    }

    /// Gives the page the keyboard inside the window that shows it. False
    /// when it is in no window yet.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub(crate) fn focus_page(&self, id: ItemId) -> bool {
        let Some(view) = self.views.get(&id) else {
            return false;
        };
        #[cfg(target_os = "macos")]
        {
            let page = crate::platform::imp::native_webview(view);
            page.window()
                .is_some_and(|window| window.makeFirstResponder(Some(&page)))
        }
        #[cfg(target_os = "windows")]
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
            use wry::WebViewExtWindows;
            // SAFETY: the controller belongs to this live view and this runs
            // on its UI thread.
            unsafe {
                view.view
                    .controller()
                    .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
            }
            .is_ok()
        }
    }

    /// One step of finding text in `id`. Results travel the view's own event
    /// permit, so a result from a view since replaced is never delivered.
    pub(crate) fn find(&mut self, id: ItemId, request: Option<FindRequest>) {
        let Some(view) = self.views.get_mut(&id) else {
            return;
        };
        let sink = self.sink.clone();
        let permit = view.event_permit.clone();
        let report = move || -> crate::platform::imp::FindReport {
            Box::new(move |query, matches, active| {
                permit.emit(
                    &sink,
                    EngineEvent::FindResult {
                        id,
                        query,
                        matches,
                        active,
                    },
                );
            })
        };
        #[cfg(target_os = "macos")]
        let native = {
            use wry::WebViewExtMacOS;
            view.view.webview()
        };
        #[cfg(target_os = "windows")]
        let native = {
            use wry::WebViewExtWindows;
            view.view.webview()
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let native = {
            use wry::WebViewExtUnix;
            view.view.webview()
        };
        let accepted =
            crate::platform::imp::find(&native, &mut view.find, request.as_ref(), report.clone());
        if !accepted {
            eprintln!("engine: find is unavailable in this web engine");
        }
        report_find_refusal(accepted, request, report());
    }

    pub(crate) fn print(&self, id: ItemId) {
        if let Some(view) = self.views.get(&id) {
            let _ = view.print();
        }
    }

    /// Opens the DevTools window of a page view and logs the outcome, with the
    /// view's state, never its URL or title. Right-click > Inspect is
    /// WebView2's own menu item (`page_open.rs` allows "inspectElement"), so a
    /// DevTools window with no "page devtools:" line came from there.
    pub(crate) fn open_devtools(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            devtools_note(devtools_missing_line());
            return;
        };
        // Off-screen views are only tracked on Windows; dormancy on both.
        #[cfg(target_os = "windows")]
        let visible = Some(!self.hidden.contains(&id));
        #[cfg(not(target_os = "windows"))]
        let visible = None;
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let suspended = Some(self.dormant.contains(&id));
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let suspended = None;
        // A sleeping view (tab sleep) is woken before its DevTools window
        // attaches, so the window never opens on a frozen page.
        #[cfg(target_os = "windows")]
        if devtools_needs_resume(suspended) {
            crate::platform::imp::resume(view);
            devtools_note("page devtools: woke the sleeping view first");
        }
        view.open_devtools();
        devtools_note(&devtools_opened_line(visible, suspended));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn devtools_lines_name_the_view_state_and_never_a_page() {
        assert_eq!(
            super::devtools_opened_line(Some(true), Some(false)),
            "page devtools: opened (visible=true, suspended=false)"
        );
        assert_eq!(
            super::devtools_opened_line(None, Some(true)),
            "page devtools: opened (visible=unknown, suspended=true)"
        );
        assert!(super::devtools_needs_resume(Some(true)));
        assert!(!super::devtools_needs_resume(Some(false)));
        assert!(!super::devtools_needs_resume(None));
        assert_eq!(
            super::devtools_missing_line(),
            "page devtools: no view for the tab"
        );
    }

    #[test]
    fn refused_find_reports_no_results_but_accepted_find_waits_for_native() {
        for accepted in [false, true] {
            let mut results = Vec::new();
            super::report_find_refusal(
                accepted,
                Some(FindRequest {
                    query: "needle".into(),
                    forward: true,
                }),
                |query, matches, active| results.push((query, matches, active)),
            );
            assert_eq!(
                results,
                if accepted {
                    vec![]
                } else {
                    vec![("needle".into(), 0, None)]
                }
            );
            super::report_find_refusal(false, None, |_, _, _| panic!("closing find has no result"));
        }
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn truncated_html_is_not_offered_for_saving() {
        assert_eq!(super::saveable_source(Some(("prefix".into(), true))), None);
        assert_eq!(super::saveable_source(None), None);
        assert_eq!(
            super::saveable_source(Some(("complete".into(), false))),
            Some("complete".into())
        );
    }

    use super::*;

    #[test]
    fn autofill_reaches_only_a_tabs_own_view() {
        let source = include_str!("page_ops.rs");
        let body = source
            .split_once("pub(crate) fn autofill_password(")
            .unwrap()
            .1
            .split_once("\n    }\n")
            .unwrap()
            .0;
        assert!(body.contains("self.views.get(&id)"));
        for agent in ["agent", "work_resources", "Work"] {
            assert!(!body.contains(agent), "{agent}");
        }
    }

    #[test]
    fn zoom_settlement_keeps_the_last_proven_native_scale_on_failure() {
        assert_eq!(settled_zoom_scale(1.0, 1.25, true), 1.25);
        assert_eq!(settled_zoom_scale(1.25, 1.5, false), 1.25);
    }
}

/// An approved AutoFill warning fills only while the document it was shown
/// for is still the one on screen.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn fills_the_page_asked_about(
    asked: Option<crate::navigation_epoch::NavigationEpoch>,
    navigation: &crate::navigation_epoch::NavigationEpochTracker,
) -> bool {
    asked.is_some()
        && navigation
            .resident_document_snapshot()
            .map(|(epoch, _)| epoch)
            == asked
}

/// Whether the page at `url` crosses the network unencrypted; an address
/// that can't be read is treated as if it did.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn resident_unencrypted(url: &str) -> bool {
    url::Url::parse(url).map_or(true, |url| {
        zephium_core::certificates::crosses_network_unencrypted(&url)
    })
}

#[cfg(test)]
mod autofill_tests {
    use super::resident_unencrypted;

    #[test]
    fn an_approval_fills_only_the_document_it_was_asked_about() {
        use crate::navigation_epoch::NavigationEpochTracker;
        use wry::{NavigationEvent, NavigationEventPhase, NavigationId};
        let event = |id: u64, phase, url: &str| NavigationEvent {
            id: NavigationId::from_raw(id),
            phase,
            url: url.to_owned(),
        };
        let navigation = NavigationEpochTracker::new();
        navigation.begin("http://shop.example/login").unwrap();
        for phase in [
            NavigationEventPhase::Started,
            NavigationEventPhase::Committed,
        ] {
            navigation.observe_navigation(&event(1, phase, "http://shop.example/login"));
        }
        let asked = navigation
            .resident_document_snapshot()
            .map(|(epoch, _)| epoch);
        assert!(super::fills_the_page_asked_about(asked, &navigation));
        assert!(!super::fills_the_page_asked_about(None, &navigation));
        // Another page commits before the approval lands.
        navigation.begin("http://other.example/").unwrap();
        for phase in [
            NavigationEventPhase::Started,
            NavigationEventPhase::Committed,
        ] {
            navigation.observe_navigation(&event(2, phase, "http://other.example/"));
        }
        assert!(!super::fills_the_page_asked_about(asked, &navigation));
    }

    #[test]
    fn autofill_asks_first_on_plain_http_and_on_an_address_it_cannot_read() {
        assert!(resident_unencrypted("http://shop.example/login"));
        assert!(resident_unencrypted("not a url"));
        assert!(!resident_unencrypted("https://shop.example/login"));
        assert!(!resident_unencrypted("http://router.lan/"));
    }
}
