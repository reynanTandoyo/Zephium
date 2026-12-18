//! Fork (T-1024): the Save video button. The host waits in the page with one
//! host-initiated asynchronous evaluation (the same way the media watch does):
//! no page-callable bridge or message handler is exposed. The script shows a
//! small button over a video the page plays from one plain https file; only a
//! trusted click answers, and the host checks the report again with
//! `zephium_core::video_save` before anything is downloaded.
//!
//! Diagnostics are closed words only: never an address, file name or title.
#![cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]

use std::cell::RefCell;

use crate::host::EngineHost;

/// The page script: an expression for a function of the token and the label.
const SCRIPT: &str = include_str!("video_save.js");

/// Longest button text kept, in characters.
const MAX_LABEL_CHARS: usize = 64;

thread_local! {
    /// The button's text, set by the desktop shell from the language. Empty
    /// until set, and then no watch starts. Read and written only on the
    /// engine host's own thread.
    static LABEL: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The label as the page may see it: no control characters, at most
/// `MAX_LABEL_CHARS` characters.
fn clean_label(label: &str) -> String {
    label
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_LABEL_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The script, applied to the token and the label as JSON strings.
fn video_save_expression(token: &str, label: &str) -> String {
    let quote = |text: &str| serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned());
    format!("{}({}, {})", SCRIPT.trim_end(), quote(token), quote(label))
}

/// A fresh token naming the button's element for one evaluation: 16 hex
/// characters from the process's random hasher keys.
fn random_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(0x5356_4944);
    format!("{:016x}", hasher.finish())
}

/// Whether a page gets the button: a persistent profile's http(s) page that is
/// not a Glance page, once the button's text is known.
fn should_watch(partition_private: bool, page_url: &str, glance: bool, label_empty: bool) -> bool {
    !label_empty
        && !partition_private
        && !glance
        && (page_url.starts_with("https://") || page_url.starts_with("http://"))
}

/// Whether the address names a video file itself (an mp4, webm or m4v path
/// on http or https), so the document the browser shows for it is a media
/// document. Such a document may never report the finished-navigation signal
/// the watch normally starts from, so the watch also starts at commit.
pub(crate) fn is_direct_video_address(address: &str) -> bool {
    let Ok(parsed) = url::Url::parse(address) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let path = parsed.path().to_ascii_lowercase();
    [".mp4", ".webm", ".m4v"]
        .iter()
        .any(|extension| path.ends_with(extension))
}

/// What a finished document does with a watch that may already be running.
#[derive(Debug, PartialEq, Eq)]
enum WatchAction {
    /// No watch is running: start one.
    Start,
    /// A watch for this very document is running: leave it.
    Keep,
    /// A watch started for another document is still marked running: its
    /// answer may never come (the document was replaced), so it is dropped
    /// and the committed document is watched instead.
    Replace,
}

/// `watched` is the document the running watch was started for, if known.
fn watch_action<E: PartialEq>(running: bool, watched: Option<E>, committed: E) -> WatchAction {
    match (running, watched) {
        (false, _) => WatchAction::Start,
        (true, Some(watched)) if watched == committed => WatchAction::Keep,
        (true, _) => WatchAction::Replace,
    }
}

fn note(line: &str) {
    crate::diagnostics::note(format_args!("{line}"));
}

impl EngineHost {
    /// Remembers the button's text for the pages watched from now on.
    pub(crate) fn set_video_save_label(&mut self, label: String) {
        let label = clean_label(&label);
        LABEL.with(|slot| *slot.borrow_mut() = label);
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod supported {
    use super::*;
    use crate::host::downloads::{DirectDownload, Source};
    use crate::navigation_epoch::NavigationEpoch;
    use std::collections::HashMap;
    use zephium_core::ids::ItemId;
    use zephium_core::ports::engine::Partition;
    use zephium_core::video_save::{parse_video_click, savable_video_url, video_filename};

    thread_local! {
        /// The document each running watch was started for. Read and written
        /// only on the engine host's own thread.
        static WATCHED: RefCell<HashMap<ItemId, NavigationEpoch>> =
            RefCell::new(HashMap::new());
    }

    #[cfg(target_os = "windows")]
    fn glance(id: ItemId) -> bool {
        crate::overlay_plan::is_glance_page(id)
    }

    #[cfg(target_os = "macos")]
    fn glance(_id: ItemId) -> bool {
        false
    }

    impl EngineHost {
        /// Starts watching the committed document of `id`, unless it is not
        /// eligible or a watch is already running.
        pub(crate) fn watch_video_save(&mut self, id: ItemId) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let Some((epoch, page_url)) = view.navigation.committed_snapshot() else {
                return;
            };
            let (generation, running) = view.video_save_watch.get();
            let watched = WATCHED.with(|slot| slot.borrow().get(&id).copied());
            match watch_action(running, watched, epoch) {
                WatchAction::Start => {}
                WatchAction::Keep => {
                    note("engine: save video watch kept (running)");
                    return;
                }
                WatchAction::Replace => {
                    // A video file opened directly (a media document) comes
                    // after a page whose watch never answered. The old answer
                    // no longer matches the generation and is ignored.
                    view.video_save_watch.set((generation, false));
                    note("engine: save video watch replaced (document)");
                }
            }
            let label = LABEL.with(|slot| slot.borrow().clone());
            let private = self
                .partitions
                .get(&id)
                .is_none_or(|partition| matches!(partition, Partition::Ephemeral(_)));
            if !should_watch(private, &page_url, glance(id), label.is_empty()) {
                return;
            }
            let generation = generation.wrapping_add(1).max(1);
            view.video_save_watch.set((generation, true));
            WATCHED.with(|slot| {
                let mut slot = slot.borrow_mut();
                slot.retain(|watched_id, _| self.views.contains_key(watched_id));
                slot.insert(id, epoch);
            });
            note("engine: save video watch started");
            self.video_save_run(id, generation, epoch);
        }

        fn video_save_run(&self, id: ItemId, generation: u64, epoch: NavigationEpoch) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let label = LABEL.with(|slot| slot.borrow().clone());
            let started = crate::platform::cosmetic_pull::evaluate(
                &view.view,
                &video_save_expression(&random_token(), &label),
                move |answer| {
                    let _ = crate::host::try_with(move |host| {
                        host.video_save_answer(id, generation, epoch, answer);
                    });
                },
            );
            if !started {
                view.video_save_watch.set((generation, false));
                note("engine: save video watch ended (not started)");
            }
        }

        fn video_save_answer(
            &mut self,
            id: ItemId,
            generation: u64,
            epoch: NavigationEpoch,
            answer: Option<String>,
        ) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            if view.video_save_watch.get() != (generation, true) {
                return;
            }
            let Some((current, page_url)) = view.navigation.committed_snapshot() else {
                view.video_save_watch.set((generation, false));
                return;
            };
            if current != epoch {
                // The answer came from the document being left; the committed
                // one is asked afresh.
                view.video_save_watch.set((generation, false));
                self.watch_video_save(id);
                return;
            }
            let Some(report) = answer.filter(|answer| !answer.is_empty()) else {
                view.video_save_watch.set((generation, false));
                note("engine: save video watch ended (no report)");
                return;
            };
            self.video_save_clicked(id, &page_url, &report);
            self.video_save_run(id, generation, epoch);
        }

        /// A trusted click reported a video. Everything is checked again here.
        fn video_save_clicked(&self, id: ItemId, page_url: &str, report: &str) {
            let Some(click) = parse_video_click(report) else {
                note("engine: save video refused (report)");
                return;
            };
            let url = match savable_video_url(page_url, &click) {
                Ok(url) => url,
                Err(reason) => {
                    note(&format!("engine: save video refused ({})", reason.name()));
                    return;
                }
            };
            let Some(view) = self.views.get(&id) else {
                return;
            };
            if self.hidden.contains(&id) || !view.presentable {
                note("engine: save video refused (not shown)");
                return;
            }
            let Some(partition) = self.partitions.get(&id).copied() else {
                note("engine: save video refused (profile)");
                return;
            };
            let Some(downloads) = self.downloads.clone() else {
                note("engine: save video refused (downloads)");
                return;
            };
            #[cfg(target_os = "windows")]
            let source = {
                use wry::WebViewExtWindows;
                Source::for_view(
                    view.event_permit.clone(),
                    view.download_surface_intent.clone(),
                    view.navigation.clone(),
                    &view.view.controller(),
                )
            };
            #[cfg(target_os = "macos")]
            let source = {
                use wry::WebViewExtMacOS;
                Source::for_view(
                    view.event_permit.clone(),
                    view.download_surface_intent.clone(),
                    view.navigation.clone(),
                    view.view.webview(),
                )
            };
            let Some(source) = source else {
                note("engine: save video refused (window)");
                return;
            };
            let direct = DirectDownload::new(
                url.clone(),
                video_filename(&url),
                // The page's origin is all the download sends as referer.
                Some(page_url.to_owned()),
                source,
            );
            self.start_direct_with_page_cookies(&downloads, partition, direct);
            note("engine: save video started");
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl EngineHost {
    pub(crate) fn watch_video_save(&mut self, _id: zephium_core::ids::ItemId) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_save_expression_escapes_a_label_with_quotes_and_script_tags() {
        let label = "Save \"video\" </script><b>\\ \u{2028} 'x'";
        let expression = video_save_expression("0123456789abcdef", label);
        assert!(expression.starts_with("(function (token, label) {"));
        let tail = expression
            .rsplit_once("})(")
            .map(|(_, tail)| tail)
            .expect("the call ends the expression");
        let arguments = tail
            .strip_suffix(')')
            .expect("the call closes the expression");
        let parsed: (String, String) =
            serde_json::from_str(&format!("[{arguments}]")).expect("two JSON strings");
        assert_eq!(parsed.0, "0123456789abcdef");
        assert_eq!(parsed.1, label);
    }

    #[test]
    fn video_save_script_only_answers_a_trusted_click_and_hides_its_resolver() {
        assert!(SCRIPT.contains("isTrusted"));
        assert!(SCRIPT.contains("attachShadow"));
        assert!(SCRIPT.contains("mode: 'closed'"));
        assert!(!SCRIPT.contains("innerHTML"));
        assert!(!SCRIPT.contains("outerHTML"));
        assert!(!SCRIPT.contains("createElement('style')"));
        // Never a global: the resolver lives in the closure only.
        assert!(!SCRIPT.contains("window."));
        assert!(!SCRIPT.contains("globalThis"));
        // The click handler returns at once unless the click is trusted.
        let click = SCRIPT
            .find("addEventListener('click'")
            .expect("a click handler");
        let trusted = SCRIPT[click..].find("isTrusted").expect("a trust check");
        let resolved = SCRIPT[click..].find("finish(").expect("an answer");
        assert!(trusted < resolved);
    }

    #[test]
    fn video_save_script_is_one_function_expression() {
        let script = SCRIPT.trim();
        assert!(script.starts_with("(function (token, label) {"));
        assert!(script.ends_with("})"));
    }

    #[test]
    fn video_save_token_is_sixteen_hex_characters_and_fresh() {
        let first = random_token();
        assert_eq!(first.len(), 16);
        assert!(first.chars().all(|character| character.is_ascii_hexdigit()));
        assert_ne!(first, random_token());
    }

    #[test]
    fn video_save_label_loses_control_characters_and_is_bounded() {
        assert_eq!(clean_label("Save\u{0}\n video"), "Save video");
        assert_eq!(clean_label(&"x".repeat(100)).chars().count(), 64);
        assert_eq!(clean_label("\n\t"), "");
    }

    #[test]
    fn video_save_should_watch_truth_table() {
        let page = "https://example.com/watch";
        assert!(should_watch(false, page, false, false));
        assert!(should_watch(false, "http://example.com/", false, false));
        // A private window, a Glance page and an unset label never watch.
        assert!(!should_watch(true, page, false, false));
        assert!(!should_watch(false, page, true, false));
        assert!(!should_watch(false, page, false, true));
        // Only web pages.
        assert!(!should_watch(false, "about:blank", false, false));
        assert!(!should_watch(false, "file:///c:/a.html", false, false));
        assert!(!should_watch(false, "zephium://newtab", false, false));
        assert!(!should_watch(false, "", false, false));
    }

    #[test]
    fn video_save_direct_video_address_is_a_web_address_of_a_video_file() {
        assert!(is_direct_video_address(
            "https://test-videos.co.uk/vids/Big_Buck_Bunny_1080_10s_30MB.mp4"
        ));
        assert!(is_direct_video_address("http://example.com/a/b.WEBM"));
        assert!(is_direct_video_address(
            "https://example.com/clip.m4v?x=1#t=2"
        ));
        // A page, a query that merely names a file, other schemes and junk.
        assert!(!is_direct_video_address("https://example.com/watch"));
        assert!(!is_direct_video_address(
            "https://example.com/watch?v=a.mp4"
        ));
        assert!(!is_direct_video_address("https://example.com/a.mp4/page"));
        assert!(!is_direct_video_address("file:///c:/a.mp4"));
        assert!(!is_direct_video_address("blob:https://example.com/a.mp4"));
        assert!(!is_direct_video_address("zephium://newtab"));
        assert!(!is_direct_video_address(""));
    }

    #[test]
    fn video_save_watch_starts_at_commit_for_a_direct_video_address() {
        // The watch of a media document must not depend on the finished
        // signal alone: the observation that runs at commit starts it too.
        let navigation = include_str!("navigation.rs");
        let observation = navigation
            .split("fn emit_navigation_observation(")
            .nth(1)
            .expect("navigation observation")
            .split("fn navigation_is_attributed(")
            .next()
            .expect("bounded navigation observation");
        assert!(observation.contains("is_direct_video_address"));
        assert!(observation.contains("watch_video_save"));
    }

    #[test]
    fn video_save_watch_action_replaces_a_watch_left_from_another_document() {
        // Nothing running: start.
        assert_eq!(watch_action(false, None, 7_u64), WatchAction::Start);
        assert_eq!(watch_action(false, Some(3_u64), 7), WatchAction::Start);
        // The same document is already watched: keep that watch.
        assert_eq!(watch_action(true, Some(7_u64), 7), WatchAction::Keep);
        // A watch of an earlier document (or of an unknown one) is dropped, so
        // a video file opened straight after a page still gets its button.
        assert_eq!(watch_action(true, Some(3_u64), 7), WatchAction::Replace);
        assert_eq!(watch_action(true, None, 7_u64), WatchAction::Replace);
    }
}
