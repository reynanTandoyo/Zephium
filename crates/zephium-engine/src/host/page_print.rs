//! Fork (T-1582): websites may open the print window, but only after the
//! person did something on the page.
//!
//! WebView2 has no event that can refuse printing started by a page, so the
//! rule lives in a document-start script, as the full lock of the privileged
//! windows does (`PAGE_PRINT_DENY_SCRIPT`). `navigator.userActivation` is of
//! no use for it: a script the host runs with `ExecuteScript` counts as a
//! click there.
//!
//! The outcome is read through one waiting host-initiated evaluation per
//! committed document, as `capture_watch.rs` does (no web message, no host
//! object). Waiting for an outcome and reporting one need a secret of this run
//! of the app, which stands only in the closure of the guard, so page script
//! can neither see nor settle the promise the host waits on. The answer still
//! comes from the page's world: only the known digits count, they become
//! fixed words, and a view gets a few lines a minute at most.
//! A frame of another site cannot reach the top page, so its outcomes are not
//! logged. The page stands still while the print window is open, so "opened"
//! is logged once that window closes.
//!
//! The clicks and keys of the AI are trusted input like those of the person,
//! and nobody would close the print window for it. So the host holds the guard
//! while the AI acts in a page (T-1622): input of that time never counts.

/// Locks `print` and `execCommand` in every frame before page script runs.
///
/// Printing needs a trusted input of the last five seconds in this frame or
/// in a same-site frame above it, and uses that input up. A page opened in a
/// window of its own (nothing to go back to) may print once without one in
/// its first thirty seconds. Until the whole set-up has succeeded nothing
/// prints. `__zephium_print_v1__` tells page script nothing but the time of
/// the last unused input, and the most it can do with it is use that up.
/// Pages get it with the secret filled in, from [`guard_script`].
pub(super) const PAGE_PRINT_GUARD_SCRIPT: &str = r#"(function(){
  'use strict';
  try {
    var page = globalThis;
    var KEY = '__zephium_print_v1__';
    var SECRET = '__SECRET__';
    var apply = Reflect.apply;
    var defineProperty = Object.defineProperty;
    var getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
    var string = String;
    var trim = String.prototype.trim;
    var toLowerCase = String.prototype.toLowerCase;
    var original = page.print;
    var request = function() { return false; };
    var print = function() { request(); };
    var descriptor = {value: print, writable: false, configurable: false, enumerable: false};
    try { apply(defineProperty, Object, [Window.prototype, 'print', descriptor]); } catch (_) {}
    try { apply(defineProperty, Object, [page, 'print', descriptor]); } catch (_) {}

    var execDescriptor = apply(getOwnPropertyDescriptor, Object, [Document.prototype, 'execCommand']);
    var execCommand = execDescriptor && execDescriptor.value;
    var guardedExecCommand = function(command) {
      var primitive;
      var normalized;
      try {
        primitive = apply(string, undefined, [command]);
        normalized = apply(toLowerCase, apply(trim, primitive, []), []);
      } catch (_) {
        return false;
      }
      if (normalized === 'print') return request();
      if (typeof execCommand !== 'function') return false;
      switch (arguments.length) {
        case 0: return apply(execCommand, this, []);
        case 1: return apply(execCommand, this, [primitive]);
        case 2: return apply(execCommand, this, [primitive, arguments[1]]);
        default: return apply(execCommand, this, [primitive, arguments[1], arguments[2]]);
      }
    };
    var execGuard = {
      value: guardedExecCommand,
      writable: false,
      configurable: false,
      enumerable: !!(execDescriptor && execDescriptor.enumerable)
    };
    try { apply(defineProperty, Object, [Document.prototype, 'execCommand', execGuard]); } catch (_) {}
    try { apply(defineProperty, Object, [document, 'execCommand', execGuard]); } catch (_) {}

    var INPUT_MS = 5000;
    var FRESH_MS = 30000;
    // Ends a hold whose end never came.
    var HOLD_MS = 30000;
    var MAX_WORDS = 4;
    var PromiseCtor = Promise;
    var above = page.parent === page ? null : page.parent;
    var topmost = page.top;
    var clock = performance;
    var now = Performance.prototype.now;
    var origin = clock.timeOrigin;
    var past = history;
    var getter = function(owner, name) {
      return apply(getOwnPropertyDescriptor, Object, [owner, name]).get;
    };
    var pastLength = getter(History.prototype, 'length');
    var trusted = getter(new Event('x'), 'isTrusted');
    var eventType = getter(Event.prototype, 'type');
    var eventTime = getter(Event.prototype, 'timeStamp');
    var currentEvent = null;
    try { currentEvent = getter(page, 'event'); } catch (_) {}
    var time = function() { return origin + apply(now, clock, []); };

    var born = time();
    var last = 0;
    var rest = 0;
    var held = 0;
    var open = false;
    var fresh = above === null;
    var words = '';
    var waiting = null;

    var wake = function(event) {
      try { if (apply(trusted, event, []) && time() >= held) last = time(); } catch (_) {}
    };
    page.addEventListener('pointerdown', wake, true);
    page.addEventListener('pointerup', wake, true);
    page.addEventListener('keydown', wake, true);
    page.addEventListener('click', wake, true);
    // document.open() removes the listeners above, so a page written into an
    // empty window is asked for the event it is handling right now.
    var handling = function() {
      try {
        var event = apply(currentEvent, page, []);
        if (time() < held) return;
        if (!event || !apply(trusted, event, [])) return;
        switch (apply(eventType, event, [])) {
          case 'pointerdown': case 'pointerup': case 'keydown': case 'click':
            var at = origin + apply(eventTime, event, []);
            if (at > last) last = at;
        }
      } catch (_) {}
    };
    // Another site's frame above throws here, which ends the chain.
    var tellAbove = function(what) {
      try { return above === null ? 0 : above[KEY](what) || 0; } catch (_) { return 0; }
    };
    var input = function() {
      handling();
      var up = tellAbove('input');
      var own = last > rest ? last : 0;
      return up > own ? up : own;
    };
    var spend = function() {
      rest = time();
      fresh = false;
      tellAbove('spend');
    };
    // Input so far is used up, and none counts until the hold ends.
    var hold = function(ms) {
      rest = time();
      fresh = false;
      held = ms === 0 ? 0 : rest + ms;
      return '';
    };
    // 1 opened, 2 refused without a click, 3 refused while one is open.
    var say = function(word) {
      if (above !== null) {
        try { topmost[KEY](word, SECRET); } catch (_) {}
        return;
      }
      if (waiting !== null) {
        var answer = waiting;
        waiting = null;
        answer(word);
      } else if (words.length < MAX_WORDS) {
        words += word;
      }
    };
    var watch = function() {
      if (waiting !== null) { waiting(''); waiting = null; }
      if (words !== '') {
        var said = words;
        words = '';
        return said;
      }
      return new PromiseCtor(function(resolve) { waiting = resolve; });
    };
    var gate = function(what, secret) {
      if (what === 'input') return input();
      if (what === 'spend') { spend(); return 0; }
      if (secret !== SECRET) return '';
      switch (what) {
        case 'watch': return watch();
        case 'hold': return hold(HOLD_MS);
        case 'free': return hold(0);
        case '1': case '2': case '3': say(what); return 0;
        default: return '';
      }
    };
    apply(defineProperty, Object, [page, KEY, {
      value: gate, writable: false, configurable: false, enumerable: false
    }]);

    request = function() {
      if (open) { say('3'); return false; }
      var at = time();
      var pressed = input();
      var allowed = pressed > 0 && at - pressed < INPUT_MS;
      // Read here: at document start the length is still the old page's.
      if (!allowed && fresh && at - born < FRESH_MS) {
        allowed = apply(pastLength, past, []) <= 1;
      }
      if (!allowed) { say('2'); return false; }
      open = true;
      // Before as well, so a beforeprint handler cannot print another frame.
      spend();
      say('1');
      try { apply(original, page, []); } finally { open = false; spend(); }
      return true;
    };
  } catch (_) {}
})()"#;

const SECRET_PLACE: &str = "__SECRET__";

/// 32 hex characters from the process's random hasher keys, one value for
/// each run of the app.
fn secret() -> &'static str {
    use std::hash::{BuildHasher, Hasher, RandomState};
    static SECRET: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SECRET.get_or_init(|| {
        let word = || RandomState::new().build_hasher().finish();
        format!("{:016x}{:016x}", word(), word())
    })
}

/// [`PAGE_PRINT_GUARD_SCRIPT`] as pages get it.
pub(super) fn guard_script() -> String {
    PAGE_PRINT_GUARD_SCRIPT.replace(SECRET_PLACE, secret())
}

#[cfg(target_os = "windows")]
mod watch {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use zephium_core::ids::ItemId;

    use crate::host::EngineHost;
    use crate::navigation_epoch::NavigationEpoch;
    use crate::platform::imp::{schedule_browser_timeout, ContentPolicyTimeout};

    /// Asks the guard of the page for `what`; empty without the guard.
    fn ask(what: &str) -> String {
        format!(
            "(function(){{try{{var w=window.__zephium_print_v1__;return typeof w==='function'?w('{what}','{}'):''}}catch(_){{return ''}}}})()",
            super::secret()
        )
    }

    /// Waits in the page for the next outcomes.
    pub(super) fn expression() -> String {
        ask("watch")
    }

    /// Starts or ends the time in which input is not the person's.
    pub(super) fn hold_expression(held: bool) -> String {
        ask(if held { "hold" } else { "free" })
    }

    /// The most outcomes one answer holds, as `MAX_WORDS` in the script.
    const MAX_WORDS: usize = 4;
    const LINES_PER_MINUTE: u8 = 6;
    const MINUTE: Duration = Duration::from_secs(60);
    /// A failed answer is asked again this many times, a second apart.
    const RETRY_LIMIT: u8 = 2;
    const RETRY_DELAY: Duration = Duration::from_secs(1);

    /// The lines of one answer; `None` unless it is only known digits.
    pub(super) fn parse_answer(answer: &str) -> Option<Vec<&'static str>> {
        if answer.is_empty() || answer.len() > MAX_WORDS {
            return None;
        }
        answer
            .bytes()
            .map(|word| match word {
                b'1' => Some("page print: opened"),
                b'2' => Some("page print: refused no click"),
                b'3' => Some("page print: refused busy"),
                _ => None,
            })
            .collect()
    }

    /// How many lines a view wrote in the current minute.
    #[derive(Clone, Copy)]
    pub(super) struct Budget {
        since: Instant,
        lines: u8,
    }

    impl Budget {
        pub(super) fn new(now: Instant) -> Self {
            Self {
                since: now,
                lines: 0,
            }
        }

        pub(super) fn take(&mut self, now: Instant) -> bool {
            if now.saturating_duration_since(self.since) >= MINUTE {
                *self = Self::new(now);
            }
            let free = self.lines < LINES_PER_MINUTE;
            self.lines += u8::from(free);
            free
        }

        /// How long until the next line is free; `None` when one is now.
        pub(super) fn pause(&self, now: Instant) -> Option<Duration> {
            let left = MINUTE.saturating_sub(now.saturating_duration_since(self.since));
            (self.lines >= LINES_PER_MINUTE && !left.is_zero()).then_some(left)
        }
    }

    struct Watch {
        generation: u64,
        /// The document being watched; `None` once the watch gave up.
        running: Option<NavigationEpoch>,
        retries: u8,
        /// Outlives the document, so reloading gives a page no more lines.
        budget: Budget,
        timer: Option<ContentPolicyTimeout>,
    }

    #[derive(Default)]
    struct Watches {
        last_generation: u64,
        views: HashMap<ItemId, Watch>,
    }

    thread_local! {
        /// Used only on the engine host's own thread.
        static WATCHES: RefCell<Watches> = RefCell::new(Watches::default());
    }

    /// Changes the watch `generation` of `id` while it still runs.
    fn with_watch<T>(
        id: ItemId,
        generation: u64,
        apply: impl FnOnce(&mut Watch) -> T,
    ) -> Option<T> {
        WATCHES.with(|slot| {
            let mut slot = slot.borrow_mut();
            let watch = slot.views.get_mut(&id)?;
            (watch.generation == generation && watch.running.is_some()).then(|| apply(watch))
        })
    }

    impl EngineHost {
        /// Starts logging how printing ends in the committed document of
        /// `id`, unless that runs already.
        pub(crate) fn watch_page_print(&self, id: ItemId) {
            let Some(epoch) = self
                .views
                .get(&id)
                .and_then(|view| view.navigation.current_committed())
            else {
                return;
            };
            let generation = WATCHES.with(|slot| {
                let mut slot = slot.borrow_mut();
                slot.views.retain(|known, _| self.views.contains_key(known));
                let known = slot.views.get(&id);
                if known.is_some_and(|watch| watch.running == Some(epoch)) {
                    return None;
                }
                let budget =
                    known.map_or_else(|| Budget::new(Instant::now()), |watch| watch.budget);
                // Unique across views, so an answer for a closed view never
                // matches the one that reuses its item id.
                slot.last_generation += 1;
                let generation = slot.last_generation;
                slot.views.insert(
                    id,
                    Watch {
                        generation,
                        running: Some(epoch),
                        retries: 0,
                        budget,
                        timer: None,
                    },
                );
                Some(generation)
            });
            if let Some(generation) = generation {
                self.page_print_ask(id, generation);
            }
        }

        /// Input in `id` does not allow printing while `held`: the AI acts
        /// there. Runs before any later command of the same view.
        pub(crate) fn page_print_hold(&self, id: ItemId, held: bool) {
            if let Some(view) = self.views.get(&id) {
                crate::platform::cosmetic_pull::evaluate(
                    &view.view,
                    &hold_expression(held),
                    |_| {},
                );
            }
        }

        fn page_print_ask(&self, id: ItemId, generation: u64) {
            let Some(view) = self.views.get(&id) else {
                return;
            };
            let asked = crate::platform::cosmetic_pull::evaluate(
                &view.view,
                &expression(),
                move |answer| {
                    let _ = crate::host::try_with(move |host| {
                        host.page_print_answer(id, generation, answer);
                    });
                },
            );
            if !asked {
                self.page_print_retry(id, generation);
            }
        }

        fn page_print_answer(&self, id: ItemId, generation: u64, answer: Option<String>) {
            let Some(epoch) = with_watch(id, generation, |watch| watch.running).flatten() else {
                return;
            };
            // An answer of the document being left is dropped.
            let current = self
                .views
                .get(&id)
                .is_some_and(|view| view.navigation.resident_media_epoch() == Some(epoch));
            let Some(lines) = answer.as_deref().filter(|_| current).and_then(parse_answer) else {
                self.page_print_retry(id, generation);
                return;
            };
            let now = Instant::now();
            let pause = with_watch(id, generation, |watch| {
                watch.retries = 0;
                for line in lines {
                    if watch.budget.take(now) {
                        crate::diagnostics::note(format_args!("{line}"));
                    }
                }
                watch.budget.pause(now)
            });
            match pause {
                Some(Some(pause)) => self.page_print_ask_later(id, generation, pause),
                Some(None) => self.page_print_ask(id, generation),
                None => {}
            }
        }

        fn page_print_retry(&self, id: ItemId, generation: u64) {
            let again = with_watch(id, generation, |watch| {
                watch.retries += 1;
                if watch.retries > RETRY_LIMIT {
                    watch.running = None;
                }
                watch.running.is_some()
            });
            if again == Some(true) {
                self.page_print_ask_later(id, generation, RETRY_DELAY);
            }
        }

        fn page_print_ask_later(&self, id: ItemId, generation: u64, delay: Duration) {
            let timer = schedule_browser_timeout(delay, move || {
                let _ = crate::host::try_with(move |host| {
                    let due = with_watch(id, generation, |watch| watch.timer.take());
                    if due.is_some() {
                        host.page_print_ask(id, generation);
                    }
                });
            });
            let _ = with_watch(id, generation, |watch| {
                if timer.is_none() {
                    watch.running = None;
                }
                watch.timer = timer;
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PAGE_PRINT_GUARD_SCRIPT as GUARD;

    fn position(text: &str) -> usize {
        GUARD
            .find(text)
            .unwrap_or_else(|| panic!("page print guard lost: {text}"))
    }

    #[test]
    fn every_lookup_path_of_print_is_locked_to_the_guard() {
        for required in [
            "apply(defineProperty, Object, [Window.prototype, 'print', descriptor])",
            "apply(defineProperty, Object, [page, 'print', descriptor])",
            "apply(defineProperty, Object, [Document.prototype, 'execCommand', execGuard])",
            "apply(defineProperty, Object, [document, 'execCommand', execGuard])",
            "if (normalized === 'print') return request();",
            "value: gate, writable: false, configurable: false",
        ] {
            position(required);
        }
        assert_eq!(GUARD.matches("writable: false").count(), 3);
        assert_eq!(GUARD.matches("configurable: false").count(), 3);
        assert!(!GUARD.contains("window.print("));
        // The one call of the real print function.
        assert_eq!(GUARD.matches("apply(original, page, [])").count(), 1);
    }

    #[test]
    fn nothing_prints_when_the_set_up_fails() {
        let locked = position("[page, 'print', descriptor]");
        assert!(position("var request = function() { return false; };") < locked);
        assert!(locked < position("request = function() {\n      if (open)"));
    }

    #[test]
    fn exec_command_converts_its_command_once_before_delegating() {
        // A hostile object may turn into a harmless command first and into
        // `print` the second time.
        assert_eq!(
            GUARD.matches("apply(string, undefined, [command])").count(),
            1
        );
        assert!(GUARD.contains("return apply(execCommand, this, [primitive, arguments[1]"));
        assert!(!GUARD.contains("apply(execCommand, this, arguments)"));
    }

    #[test]
    fn only_trusted_input_counts_and_never_user_activation() {
        for kind in ["pointerdown", "pointerup", "keydown", "click"] {
            position(&format!("page.addEventListener('{kind}', wake, true)"));
        }
        position("if (apply(trusted, event, []) && time() >= held) last = time();");
        position("if (!event || !apply(trusted, event, [])) return;");
        assert!(!GUARD.contains("userActivation"));
    }

    #[test]
    fn input_while_the_ai_acts_never_allows_printing() {
        // Both ways an input is noticed look at the hold first.
        let asked = position("if (time() < held) return;");
        assert!(asked < position("if (!event || !apply(trusted, event, [])) return;"));
        // Start and end use up earlier input and the one print of a new page.
        let hold =
            position("var hold = function(ms) {\n      rest = time();\n      fresh = false;");
        assert!(hold < position("held = ms === 0 ? 0 : rest + ms;"));
        // Only the host may hold the guard or end a hold.
        let refused = position("if (secret !== SECRET) return '';");
        assert!(refused < position("case 'hold': return hold(HOLD_MS);"));
        assert!(refused < position("case 'free': return hold(0);"));
    }

    #[test]
    fn input_is_used_up_before_and_after_the_print_window() {
        let print = position("apply(original, page, [])");
        assert!(position("spend();\n      say('1');") < print);
        assert!(print < position("finally { open = false; spend(); }"));
        position("tellAbove('spend')");
        position("var INPUT_MS = 5000;");
    }

    #[test]
    fn a_page_without_input_prints_only_fresh_and_without_history() {
        position("var fresh = above === null;");
        position("var FRESH_MS = 30000;");
        // Read when print is called; at document start it is still stale.
        let read = "apply(pastLength, past, []) <= 1";
        assert_eq!(GUARD.matches("apply(pastLength").count(), 1);
        assert!(position("if (!allowed && fresh && at - born < FRESH_MS)") < position(read));
    }

    #[test]
    fn page_script_can_neither_wait_for_nor_report_an_outcome() {
        let refused = position("if (secret !== SECRET) return '';");
        assert!(refused < position("case 'watch': return watch();"));
        assert!(refused < position("case '1': case '2': case '3': say(what)"));
        // Page script can read the text of the functions it can reach, so
        // the secret itself stands outside all of them, once.
        assert_eq!(GUARD.matches(super::SECRET_PLACE).count(), 1);
        let filled = super::guard_script();
        assert!(!filled.contains(super::SECRET_PLACE));
        assert_eq!(super::secret().len(), 32);
        assert_eq!(filled.matches(super::secret()).count(), 1);
    }

    #[cfg(target_os = "windows")]
    mod log {
        use super::super::watch::{expression, hold_expression, parse_answer, Budget};
        use std::time::{Duration, Instant};

        #[test]
        fn only_known_outcomes_become_fixed_lines() {
            assert_eq!(parse_answer("1"), Some(vec!["page print: opened"]));
            assert_eq!(
                parse_answer("23"),
                Some(vec![
                    "page print: refused no click",
                    "page print: refused busy"
                ])
            );
            for forged in ["", "0", "12345", "1 ", "https://example.com", "\u{661}"] {
                assert_eq!(parse_answer(forged), None, "{forged:?}");
            }
        }

        #[test]
        fn a_view_gets_six_lines_a_minute() {
            let start = Instant::now();
            let mut budget = Budget::new(start);
            assert_eq!((0..20).filter(|_| budget.take(start)).count(), 6);
            let later = start + Duration::from_secs(20);
            assert_eq!(budget.pause(later), Some(Duration::from_secs(40)));
            let next = start + Duration::from_secs(60);
            assert_eq!(budget.pause(next), None);
            assert!(budget.take(next));
            assert_eq!(budget.pause(next), None);
        }

        #[test]
        fn the_host_asks_the_function_the_guard_defines() {
            super::position("var KEY = '__zephium_print_v1__';");
            super::position("case 'watch': return watch();");
            let asked = expression();
            assert!(asked.contains("window.__zephium_print_v1__"));
            assert!(asked.contains(&format!("w('watch','{}')", super::super::secret())));
            assert!(hold_expression(true).contains("w('hold','"));
            assert!(hold_expression(false).contains("w('free','"));
        }
    }
}
