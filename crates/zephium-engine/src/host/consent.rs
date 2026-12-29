//! Fork (T-1486): refuses the cookie banner of a web page, once per document.
//!
//! The shell decides which documents get it. The host waits for the document
//! to be parsed, lets `zephium-consent` pick the script for its address on a
//! thread of its own, and runs it through one pending host-initiated
//! evaluation, as `capture_watch.rs` does (no web message, no host object).
//! A frame gets a script only when a rule names its address. WebView2 cannot
//! wait for a script in a frame, so that answer is read a few times a second
//! while the script runs. All answers of a page become one outcome for the
//! exact navigation they belong to; an answer of a page since left is
//! dropped. Page script can forge an answer, so only the known words count,
//! and the outcome is only ever shown or counted.
//!
//! The scripts never accept. A frame that closes while its script is running,
//! with no click of the person in it, was closed by the script's own answer.

use std::cell::RefCell;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use zephium_consent::{script_for, Frame, Mode, Outcome};
use zephium_core::ids::ItemId;
use zephium_core::ports::engine::{CookieBannerOutcome, EngineEvent, NavigationPresentationId};

use super::EngineHost;
use crate::navigation_epoch::NavigationEpoch;
use crate::platform::imp::consent_frames::{ConsentFrames, FrameEvent};
use crate::platform::imp::{schedule_browser_timeout, ContentPolicyTimeout};

/// The script ends itself after 15 seconds; these only catch a lost one.
const PAGE_LIMIT: Duration = Duration::from_secs(20);
const FRAME_LIMIT: Duration = Duration::from_secs(17);
/// How long after the page's own answer a banner frame may still turn up.
const FRAME_GRACE: Duration = Duration::from_secs(3);
const READ_EVERY: Duration = Duration::from_millis(250);
/// Frames of one page whose address is looked up, and those that get a
/// script.
const MAX_FRAME_LOOKUPS: usize = 64;
const MAX_FRAME_SCRIPTS: usize = 8;

/// Answers `ready` once the document is parsed.
const READY: &str = "(document.readyState==='loading'?new Promise(ready=>document.addEventListener('DOMContentLoaded',()=>ready('ready'),{once:true})):'ready')";

/// Whether a window with a password or payment field is in front: a dialog,
/// or a box fixed over the page. `whole` counts the document as the window.
const SECRET_WINDOW: &str = r#"((whole)=>{
const inWindow=(field)=>{for(let el=field;el&&el!==document.body;el=el.parentElement){
if(el.matches('dialog,[role="dialog"],[role="alertdialog"],[aria-modal="true"]'))return true;
if(getComputedStyle(el).position==='fixed'&&(el.offsetWidth<innerWidth||el.offsetHeight<innerHeight))return true}
return false};
return [...document.querySelectorAll('input[type="password"],input[autocomplete*="cc-"]')].some((field)=>{
const box=field.getBoundingClientRect();
if(!box.width||!box.height||document.elementFromPoint(box.x+box.width/2,box.y+box.height/2)!==field)return false;
return whole||inWindow(field)})})"#;

/// Reads the word of the script a frame runs.
const READ_FRAME: &str =
    "(()=>{const read=window.__zephium_consent_v1__;return typeof read==='function'?read():''})()";

/// `script`, unless a window with a password or payment field is in front.
fn guarded(script: &str, whole: bool) -> String {
    [
        "(",
        SECRET_WINDOW,
        if whole { "(true)" } else { "(false)" },
        "?'none':(\n",
        script,
        "\n))",
    ]
    .concat()
}

/// Starts `script` in a frame and keeps its word where [`READ_FRAME`] finds
/// it.
fn in_frame(script: &str) -> String {
    [
        "(()=>{const key='__zephium_consent_v1__';if(key in window)return '';let word='';\
         Object.defineProperty(window,key,{value:()=>word||(navigator.userActivation?.hasBeenActive?'touched':'running')});\
         new Promise((start)=>start(",
        &guarded(script, true),
        ")).then((answer)=>{word=String(answer)},()=>{word='failed'});return 'started'})()",
    ]
    .concat()
}

/// What a frame's script says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameWord {
    Running,
    /// Running, and the person clicked in the frame.
    Touched,
    Done(Outcome),
    /// No script is there.
    Gone,
    Unknown,
}

fn frame_word(word: &str) -> FrameWord {
    match word {
        "running" => FrameWord::Running,
        "touched" => FrameWord::Touched,
        "" => FrameWord::Gone,
        word => Outcome::parse(word).map_or(FrameWord::Unknown, FrameWord::Done),
    }
}

/// Of several answers of one page the higher one counts.
fn rank(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::None => 0,
        Outcome::Failed => 1,
        Outcome::Hidden => 2,
        Outcome::Essential => 3,
        Outcome::Refused => 4,
    }
}

fn reported(outcome: Outcome) -> CookieBannerOutcome {
    match outcome {
        Outcome::Refused => CookieBannerOutcome::Refused,
        Outcome::Essential => CookieBannerOutcome::Essential,
        Outcome::Hidden => CookieBannerOutcome::Hidden,
        Outcome::None => CookieBannerOutcome::None,
        Outcome::Failed => CookieBannerOutcome::Failed,
    }
}

#[derive(Debug)]
struct AskedFrame {
    key: u64,
    since: Instant,
    running: bool,
    touched: bool,
}

/// What is known of one document so far.
#[derive(Debug, Default)]
struct Progress {
    /// When the document was ready for its script.
    begun: Option<Instant>,
    answered: Option<Instant>,
    /// Addresses being looked up on the other thread.
    lookups: usize,
    frame_lookups: usize,
    frame_scripts: usize,
    frames: Vec<AskedFrame>,
    best: Option<Outcome>,
}

impl Progress {
    fn record(&mut self, outcome: Outcome) {
        if self.best.is_none_or(|best| rank(best) < rank(outcome)) {
            self.best = Some(outcome);
        }
    }

    fn page_answered(&mut self, outcome: Outcome, now: Instant) {
        self.answered = Some(now);
        self.record(outcome);
    }

    fn frame_started(&mut self, key: u64, now: Instant) {
        self.frame_scripts += 1;
        self.frames.push(AskedFrame {
            key,
            since: now,
            running: false,
            touched: false,
        });
    }

    fn frame_said(&mut self, key: u64, word: FrameWord) {
        let Some(index) = self.frames.iter().position(|frame| frame.key == key) else {
            return;
        };
        match word {
            FrameWord::Running => self.frames[index].running = true,
            FrameWord::Touched => self.frames[index].touched = true,
            FrameWord::Done(_) | FrameWord::Gone | FrameWord::Unknown => {
                self.frames.swap_remove(index);
                match word {
                    FrameWord::Done(outcome) => self.record(outcome),
                    FrameWord::Unknown => self.record(Outcome::Failed),
                    _ => {}
                }
            }
        }
    }

    /// The frame closed or went on. True when its own script did that: it was
    /// seen running, the person did not click there and the page stays.
    fn frame_left(&mut self, key: u64, page_stays: bool) -> bool {
        let Some(index) = self.frames.iter().position(|frame| frame.key == key) else {
            return false;
        };
        let frame = self.frames.swap_remove(index);
        let answered = frame.running && !frame.touched && page_stays;
        if answered {
            self.record(Outcome::Refused);
        }
        answered
    }

    /// Gives up on frames whose script must have ended long ago.
    fn expire(&mut self, now: Instant) {
        let before = self.frames.len();
        self.frames
            .retain(|frame| now.saturating_duration_since(frame.since) < FRAME_LIMIT);
        if self.frames.len() < before {
            self.record(Outcome::Failed);
        }
    }

    /// The outcome of the page, once nothing better can follow.
    fn verdict(&self, now: Instant) -> Option<Outcome> {
        if let Some(best @ (Outcome::Refused | Outcome::Essential)) = self.best {
            return Some(best);
        }
        let since = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        let over = since(self.begun).is_some_and(|time| time >= PAGE_LIMIT);
        let quiet = self.frames.is_empty()
            && self.lookups == 0
            && since(self.answered).is_some_and(|time| time >= FRAME_GRACE);
        (over || quiet).then(|| self.best.unwrap_or(Outcome::Failed))
    }

    /// When to look again; `None` while only the document can go on.
    fn next_look(&self, now: Instant) -> Option<Duration> {
        if !self.frames.is_empty() {
            return Some(READ_EVERY);
        }
        let end = match self.answered.filter(|_| self.lookups == 0) {
            Some(answered) => answered + FRAME_GRACE,
            None => self.begun? + PAGE_LIMIT,
        };
        Some(
            end.saturating_duration_since(now)
                .max(Duration::from_millis(1)),
        )
    }
}

/// The run of one document.
struct Page {
    generation: u64,
    epoch: NavigationEpoch,
    /// The question whether the document is ready is still open.
    asking: bool,
    settled: bool,
    progress: Progress,
    timer: Option<ContentPolicyTimeout>,
}

/// Whether an answer for `asked` may still change the page: it is of the
/// same run, and that run's document is the one the view holds.
fn is_current<E: PartialEq>(asked: u64, run: u64, document: E, resident: Option<E>) -> bool {
    asked == run && resident == Some(document)
}

/// Held by each physical view and dropped with it, which ends the frame
/// watch and a pending look.
#[derive(Default)]
pub(super) struct ViewConsent {
    frames: RefCell<Option<ConsentFrames>>,
    page: RefCell<Option<Page>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Page,
    Frame(u64),
}

type Job = Box<dyn FnOnce() + Send>;

thread_local! {
    static NEXT_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    static WORKER: RefCell<Option<mpsc::SyncSender<Job>>> = const { RefCell::new(None) };
}

/// Runs `job` on the one thread that picks scripts: the first pick unpacks
/// the rules, which would hold up the window for a tenth of a second. False
/// when it cannot take the job.
fn in_background(job: impl FnOnce() + Send + 'static) -> bool {
    WORKER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let (sender, jobs) = mpsc::sync_channel::<Job>(256);
            let thread = std::thread::Builder::new()
                .name("cookie-banner".into())
                .spawn(move || {
                    while let Ok(job) = jobs.recv() {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                    }
                });
            *slot = thread.is_ok().then_some(sender);
        }
        slot.as_ref()
            .is_some_and(|sender| sender.try_send(Box::new(job)).is_ok())
    })
}

fn note(line: &str) {
    crate::diagnostics::note(format_args!("engine: cookie banner {line}"));
}

impl EngineHost {
    /// Watches the frames of `id` from its first document on, so a banner
    /// frame is known when the script is to run in it. Nothing runs before
    /// [`Self::refuse_cookie_banner`] asks.
    pub(super) fn watch_consent_frames(&self, id: ItemId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        if view.consent.frames.borrow().is_some() {
            return;
        }
        let frames = ConsentFrames::install(&view.view, move |event| {
            let _ = crate::host::try_with(move |host| host.consent_frame(id, event));
        });
        *view.consent.frames.borrow_mut() = frames;
    }

    /// Refuses the banner of the document `navigation` committed in `id`.
    /// Asking again starts nothing twice; it only repeats a first step that
    /// failed.
    pub(crate) fn refuse_cookie_banner(&self, id: ItemId, navigation: NavigationPresentationId) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let Some((epoch, address)) = view.navigation.committed_snapshot() else {
            return;
        };
        if epoch.presentation_id() != navigation
            || view.navigation.document_replaced(epoch)
            || !(address.starts_with("https://") || address.starts_with("http://"))
        {
            return;
        }
        let known = view.consent.page.borrow_mut().as_mut().and_then(|page| {
            (page.epoch == epoch).then(|| {
                let repeat = !page.settled && !page.asking && page.progress.begun.is_none();
                page.asking |= repeat;
                repeat.then_some(page.generation)
            })
        });
        let generation = match known {
            Some(None) => return,
            Some(Some(generation)) => generation,
            None => {
                // Unique across views, so an answer for a closed view can
                // never match the replacement that reuses its item id.
                let generation = NEXT_GENERATION.with(|next| next.replace(next.get() + 1));
                let page = Page {
                    generation,
                    epoch,
                    asking: true,
                    settled: false,
                    progress: Progress::default(),
                    timer: None,
                };
                drop(view.consent.page.replace(Some(page)));
                let waiting = view
                    .consent
                    .frames
                    .borrow()
                    .as_ref()
                    .map(ConsentFrames::waiting)
                    .unwrap_or_default();
                for key in waiting {
                    self.consent_look_up_frame(id, generation, key);
                }
                generation
            }
        };
        let asked = crate::platform::cosmetic_pull::evaluate(&view.view, READY, move |answer| {
            let _ = crate::host::try_with(move |host| {
                host.consent_document_ready(id, generation, answer.as_deref() == Some("ready"));
            });
        });
        if !asked {
            self.consent_document_ready(id, generation, false);
        }
    }

    /// Changes the run `generation` of `id` while it is open and its document
    /// is still the one the view holds.
    fn consent_page<T>(
        &self,
        id: ItemId,
        generation: u64,
        apply: impl FnOnce(&mut Page) -> T,
    ) -> Option<T> {
        let view = self.views.get(&id)?;
        let mut slot = view.consent.page.borrow_mut();
        let page = slot.as_mut()?;
        if !is_current(
            generation,
            page.generation,
            page.epoch,
            view.navigation.resident_media_epoch(),
        ) {
            if generation == page.generation {
                // Its document is gone; nothing is to be looked at again.
                *slot = None;
            }
            return None;
        }
        (!page.settled).then(|| apply(page))
    }

    fn consent_document_ready(&self, id: ItemId, generation: u64, ready: bool) {
        let begins = self.consent_page(id, generation, |page| {
            page.asking = false;
            let begins = ready && page.progress.begun.is_none();
            if begins {
                page.progress.begun = Some(Instant::now());
            }
            begins
        });
        if begins != Some(true) {
            return;
        }
        let address = self
            .views
            .get(&id)
            .and_then(|view| view.navigation.resident_document_snapshot())
            .map(|(_, address)| address);
        if let Some(address) = address {
            self.consent_look_up(id, generation, Source::Page, address);
        }
        self.consent_go_on(id, generation);
    }

    /// Picks the script for `address` on the other thread.
    fn consent_look_up(&self, id: ItemId, generation: u64, source: Source, address: String) {
        let dispatch = self.main_dispatch.clone();
        let taken = in_background(move || {
            let script = match source {
                Source::Page => script_for(&address, Frame::Main, Mode::Refuse)
                    .map(|script| guarded(&script, false)),
                Source::Frame(_) => {
                    script_for(&address, Frame::Child, Mode::Refuse).map(|script| in_frame(&script))
                }
            };
            let _ = dispatch(Box::new(move || {
                let _ = crate::host::try_with(move |host| {
                    host.consent_looked_up(id, generation, source, &address, script);
                });
            }));
        });
        let _ = self.consent_page(id, generation, |page| {
            if taken {
                page.progress.lookups += 1;
            } else if source == Source::Page {
                note("script failed (no thread)");
                page.progress.page_answered(Outcome::Failed, Instant::now());
            }
        });
    }

    fn consent_look_up_frame(&self, id: ItemId, generation: u64, key: u64) {
        let address = self
            .views
            .get(&id)
            .and_then(|view| view.consent.frames.borrow().as_ref()?.address(key));
        let Some(address) = address else {
            return;
        };
        let admitted = self.consent_page(id, generation, |page| {
            page.progress.frame_lookups += 1;
            page.progress.frame_lookups <= MAX_FRAME_LOOKUPS
        });
        if admitted == Some(true) {
            self.consent_look_up(id, generation, Source::Frame(key), address);
        }
    }

    fn consent_looked_up(
        &self,
        id: ItemId,
        generation: u64,
        source: Source,
        address: &str,
        script: Option<String>,
    ) {
        let frame_scripts = self.consent_page(id, generation, |page| {
            page.progress.lookups = page.progress.lookups.saturating_sub(1);
            page.progress.frame_scripts
        });
        let (Some(frame_scripts), Some(view)) = (frame_scripts, self.views.get(&id)) else {
            return;
        };
        if view.navigation.has_assistant_edit() {
            // The assistant fills in this page; nothing else acts in it.
            note("left alone (assistant)");
            let _ = self.consent_page(id, generation, |page| {
                page.settled = true;
                page.timer = None;
            });
            return;
        }
        match (source, script) {
            (Source::Page, Some(script)) => {
                let started =
                    crate::platform::cosmetic_pull::evaluate(&view.view, &script, move |answer| {
                        let _ = crate::host::try_with(move |host| {
                            host.consent_page_answered(id, generation, answer.as_deref());
                        });
                    });
                if !started {
                    self.consent_page_failed(id, generation, "script failed (not started)");
                }
            }
            (Source::Page, None) => {
                self.consent_page_failed(id, generation, "script failed (no script)");
            }
            (Source::Frame(key), Some(script)) if frame_scripts < MAX_FRAME_SCRIPTS => {
                let started = view
                    .consent
                    .frames
                    .borrow()
                    .as_ref()
                    .is_some_and(|frames| frames.start(key, address, &script));
                if started {
                    note("frame script started");
                    let _ = self.consent_page(id, generation, |page| {
                        page.progress.frame_started(key, Instant::now());
                    });
                }
            }
            (Source::Frame(_), _) => {}
        }
        self.consent_go_on(id, generation);
    }

    fn consent_page_failed(&self, id: ItemId, generation: u64, why: &str) {
        note(why);
        let _ = self.consent_page(id, generation, |page| {
            page.progress.page_answered(Outcome::Failed, Instant::now());
        });
    }

    fn consent_page_answered(&self, id: ItemId, generation: u64, answer: Option<&str>) {
        let outcome = answer.and_then(Outcome::parse);
        let _ = self.consent_page(id, generation, |page| {
            if outcome.is_none() {
                note(if answer.is_some() {
                    "script failed (unknown word)"
                } else {
                    "script failed (no answer)"
                });
            }
            page.progress
                .page_answered(outcome.unwrap_or(Outcome::Failed), Instant::now());
        });
        self.consent_go_on(id, generation);
    }

    /// A frame of `id` has a document, or lost the one a script ran in.
    fn consent_frame(&self, id: ItemId, event: FrameEvent) {
        let Some(view) = self.views.get(&id) else {
            return;
        };
        let run = view
            .consent
            .page
            .borrow()
            .as_ref()
            .map(|page| (page.generation, page.epoch));
        let Some((generation, epoch)) = run else {
            return;
        };
        match event {
            FrameEvent::Ready(key) => self.consent_look_up_frame(id, generation, key),
            FrameEvent::Left(key) => {
                // On the way to another page every frame closes.
                let page_stays = view.navigation.current_committed() == Some(epoch);
                let answered = self.consent_page(id, generation, |page| {
                    page.progress.frame_left(key, page_stays)
                });
                if answered == Some(true) {
                    note("frame closed by its answer");
                }
                self.consent_go_on(id, generation);
            }
        }
    }

    /// Reads the frames whose script runs.
    fn consent_look(&self, id: ItemId, generation: u64) {
        let keys = self.consent_page(id, generation, |page| {
            page.timer = None;
            page.progress.expire(Instant::now());
            page.progress
                .frames
                .iter()
                .map(|frame| frame.key)
                .collect::<Vec<_>>()
        });
        let (Some(keys), Some(view)) = (keys, self.views.get(&id)) else {
            return;
        };
        if let Some(frames) = view.consent.frames.borrow().as_ref() {
            for key in keys {
                frames.run(key, READ_FRAME, move |word| {
                    let Some(word) = word else {
                        return;
                    };
                    let _ = crate::host::try_with(move |host| {
                        host.consent_frame_said(id, generation, key, frame_word(&word));
                    });
                });
            }
        }
        self.consent_go_on(id, generation);
    }

    fn consent_frame_said(&self, id: ItemId, generation: u64, key: u64, word: FrameWord) {
        let _ = self.consent_page(id, generation, |page| {
            if word == FrameWord::Unknown {
                note("frame failed (unknown word)");
            }
            page.progress.frame_said(key, word);
        });
        if !matches!(word, FrameWord::Running | FrameWord::Touched) {
            self.consent_go_on(id, generation);
        }
    }

    /// Reports the outcome when it is known, else looks again later.
    fn consent_go_on(&self, id: ItemId, generation: u64) {
        let now = Instant::now();
        let settled = self.consent_page(id, generation, |page| {
            let Some(outcome) = page.progress.verdict(now) else {
                page.timer = page.progress.next_look(now).and_then(|delay| {
                    schedule_browser_timeout(delay, move || {
                        let _ =
                            crate::host::try_with(move |host| host.consent_look(id, generation));
                    })
                });
                return None;
            };
            page.settled = true;
            page.timer = None;
            Some((page.epoch, outcome))
        });
        let (Some(Some((epoch, outcome))), Some(view)) = (settled, self.views.get(&id)) else {
            return;
        };
        view.event_permit.emit(
            &self.sink,
            EngineEvent::CookieBanner {
                id,
                navigation: epoch.presentation_id(),
                outcome: reported(outcome),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation_epoch::NavigationEpochTracker;

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn an_answer_of_a_page_since_left_is_dropped() {
        let tracker = NavigationEpochTracker::new();
        let old = tracker.begin("https://old.example/").unwrap();
        let new = tracker.begin("https://new.example/").unwrap();
        assert!(is_current(7, 7, old, Some(old)));
        assert!(!is_current(7, 7, old, Some(new)), "another document");
        assert!(!is_current(7, 8, new, Some(new)), "an earlier run");
        assert!(!is_current(7, 7, old, None), "the view is gone");
    }

    #[test]
    fn only_the_known_words_of_a_page_count() {
        assert_eq!(frame_word("running"), FrameWord::Running);
        assert_eq!(frame_word("touched"), FrameWord::Touched);
        assert_eq!(frame_word(""), FrameWord::Gone);
        assert_eq!(frame_word("refused"), FrameWord::Done(Outcome::Refused));
        for word in ["accepted", "Refused", "refused ", "null", "<b>refused</b>"] {
            assert_eq!(frame_word(word), FrameWord::Unknown, "{word}");
            assert_eq!(Outcome::parse(word), None, "{word}");
        }
        let now = Instant::now();
        let mut progress = Progress::default();
        progress.frame_started(1, now);
        progress.frame_said(1, FrameWord::Unknown);
        assert_eq!(progress.best, Some(Outcome::Failed));
    }

    #[test]
    fn the_better_answer_of_page_and_frame_counts() {
        let start = Instant::now();
        let mut progress = Progress {
            begun: Some(start),
            ..Progress::default()
        };
        progress.frame_started(1, start);
        progress.page_answered(Outcome::Hidden, start);
        // The frame may still refuse what the page only hid.
        assert_eq!(progress.verdict(after(start, 10)), None);
        progress.frame_said(1, FrameWord::Done(Outcome::Refused));
        assert_eq!(progress.verdict(start), Some(Outcome::Refused));
        progress.record(Outcome::None);
        assert_eq!(progress.best, Some(Outcome::Refused));
    }

    #[test]
    fn a_page_without_a_frame_ends_after_a_short_grace() {
        let start = Instant::now();
        let mut progress = Progress {
            begun: Some(start),
            ..Progress::default()
        };
        assert_eq!(progress.verdict(start), None);
        assert_eq!(progress.next_look(start), Some(PAGE_LIMIT));
        progress.page_answered(Outcome::None, start);
        assert_eq!(progress.verdict(start), None);
        assert_eq!(progress.next_look(start), Some(FRAME_GRACE));
        assert_eq!(progress.verdict(start + FRAME_GRACE), Some(Outcome::None));
        // A frame whose address is still looked up is waited for.
        progress.lookups = 1;
        assert_eq!(progress.verdict(start + FRAME_GRACE), None);
        assert_eq!(progress.verdict(start + PAGE_LIMIT), Some(Outcome::None));
    }

    #[test]
    fn a_lost_script_ends_as_failed() {
        let start = Instant::now();
        let mut progress = Progress::default();
        assert_eq!(progress.next_look(start), None);
        assert_eq!(progress.verdict(after(start, 60)), None);
        progress.begun = Some(start);
        assert_eq!(progress.verdict(start + PAGE_LIMIT), Some(Outcome::Failed));
        progress.page_answered(Outcome::None, start);
        progress.frame_started(1, start);
        progress.expire(after(start, 1));
        assert_eq!(progress.frames.len(), 1);
        progress.expire(start + FRAME_LIMIT);
        assert!(progress.frames.is_empty());
        assert_eq!(progress.best, Some(Outcome::Failed));
    }

    #[test]
    fn a_frame_closed_by_its_script_counts_as_refused() {
        let now = Instant::now();
        let left = |words: &[FrameWord], page_stays| {
            let mut progress = Progress::default();
            progress.frame_started(1, now);
            for word in words {
                progress.frame_said(1, *word);
            }
            (progress.frame_left(1, page_stays), progress.best)
        };
        let running = [FrameWord::Running];
        assert_eq!(left(&running, true), (true, Some(Outcome::Refused)));
        assert_eq!(left(&running, false), (false, None), "the page goes");
        assert_eq!(left(&[], true), (false, None), "never seen running");
        let clicked = [FrameWord::Running, FrameWord::Touched];
        assert_eq!(left(&clicked, true), (false, None), "the person's click");
        assert!(!Progress::default().frame_left(1, true), "never asked");
    }

    #[test]
    fn the_scripts_hold_their_guard_and_no_way_back_to_the_host() {
        let page = guarded("SCRIPT", false);
        assert!(page.contains("(false)?'none':(\nSCRIPT\n))"));
        let frame = in_frame("SCRIPT");
        assert!(frame.contains("(true)?'none':(\nSCRIPT\n))"));
        assert!(READ_FRAME.contains("__zephium_consent_v1__"));
        for script in [READY, READ_FRAME, &page, &frame] {
            for channel in ["chrome.webview", "postMessage", "fetch(", "location"] {
                assert!(!script.contains(channel), "{channel}");
            }
        }
    }

    #[test]
    fn a_banner_is_left_alone_while_a_password_window_is_in_front() {
        let output = std::process::Command::new("node")
            .arg("-e")
            .arg(
                r#"
const assert = require('node:assert/strict');
const vm = require('node:vm');
const [page, frame, read] = process.argv.slice(1);
function world({field, parent, active} = {}) {
  const body = {};
  const element = (options, parentElement) => ({
    offsetWidth: options.width ?? 100, offsetHeight: 100, parentElement,
    position: options.position ?? 'static', matches: () => options.dialog === true,
    getBoundingClientRect: () => ({x: 0, y: 0, width: 10, height: 10}),
  });
  const input = field && element({}, element(parent ?? {}, body));
  const context = vm.createContext({
    innerWidth: 1000, innerHeight: 800, navigator: {userActivation: {hasBeenActive: active === true}},
    getComputedStyle: el => ({position: el.position}),
    document: {body, querySelectorAll: () => input ? [input] : [],
      elementFromPoint: () => field === 'covered' ? {} : input},
  });
  context.window = context;
  return context;
}
const run = (script, options) => vm.runInContext(script, world(options));
let finished = false;
process.on('exit', () => { if (!finished) process.exitCode = 1; });
(async () => {
  assert.equal(await run(page), 'refused');
  assert.equal(await run(page, {field: 'shown'}), 'refused');
  assert.equal(await run(page, {field: 'shown', parent: {dialog: true}}), 'none');
  assert.equal(await run(page, {field: 'shown', parent: {position: 'fixed'}}), 'none');
  assert.equal(await run(page, {field: 'covered', parent: {dialog: true}}), 'refused');

  const context = world();
  assert.equal(vm.runInContext(read, context), '');
  assert.equal(vm.runInContext(frame, context), 'started');
  assert.equal(vm.runInContext(read, context), 'running');
  assert.equal(vm.runInContext(frame, context), '');
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(vm.runInContext(read, context), 'refused');

  const clicked = world({active: true});
  vm.runInContext(frame, clicked);
  assert.equal(vm.runInContext(read, clicked), 'touched');

  const secret = world({field: 'shown'});
  vm.runInContext(frame, secret);
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(vm.runInContext(read, secret), 'none');
  finished = true;
})().catch(error => { console.error(error); process.exitCode = 1; });
"#,
            )
            .arg(guarded("Promise.resolve('refused')", false))
            .arg(in_frame("Promise.resolve('refused')"))
            .arg(READ_FRAME)
            .output()
            .expect("Node runs the cookie banner guard");
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
