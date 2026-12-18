//! Fork (T-986): the booster coordinator. The takeover happens at the one
//! point where the native download is still held: its staging destination is
//! saved and its destination reply is not answered yet. A boostable download
//! is probed there; on yes the native transfer is let go silently and the
//! booster fetches into the same staging payload, on no (or no answer in
//! time) the untouched original response continues as before. A finished
//! boosted download is published exactly like a native one. Booster
//! callbacks only send messages; every state change happens in `message`.
//! Diagnostics never carry a URL, path, cookie or file name.

use super::*;

use std::fmt;

use zephium_download_booster::journal::{Journal, JOURNAL_VERSION};
use zephium_download_booster::limit::RateLimit;
use zephium_download_booster::plan::{plan_parts, MAX_PARTS};
use zephium_download_booster::probe::{DeclineReason, ProbeVerdict};
use zephium_download_booster::{BoostRequest, Booster, JobEvent, JobHandle, PauseReason};

use super::boost_policy::{self, BoostHeaders};

/// Journals are saved at most this often while a download runs.
const JOURNAL_SAVE_EVERY: Duration = Duration::from_secs(2);
/// A probe with no verdict after this long falls back to the native transfer.
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);
/// How long the cleanup of a cancelled job waits for it to close its file.
const JOB_CLOSE_WAIT: Duration = Duration::from_secs(5);
/// Longest page address read for the referer.
const MAX_PAGE_ADDRESS: usize = zephium_core::navigation::MAX_URL_BYTES;

/// The page view a boost candidate's cookies are read from, kept from the
/// moment its source is let go until the takeover is decided.
#[cfg(target_os = "windows")]
pub(super) type BoostView = webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;

/// A download the booster probes or runs.
pub(super) struct BoostState {
    pub(super) request: BoostRequest,
    /// Set once the server said yes; none while probing.
    pub(super) journal: Option<Journal>,
    pub(super) connections: u8,
    pub(super) journal_saved: Instant,
    /// The journal the store was last asked to keep (T-1151).
    pub(super) journal_kept: JournalKept,
    /// Some while the probe runs.
    pub(super) probe_started: Option<Instant>,
    pub(super) user_paused: bool,
    pub(super) scheduled_at: Option<i64>,
    /// Some while a job is about to start and fresh headers are awaited.
    pub(super) wait: Option<HeaderWait>,
}

/// Fork (T-1151): the journal text the store was last asked to keep for a
/// download, and whether the store refused it. At quit a journal the store
/// already holds is not written again (and not reported as unsaved).
#[derive(Default)]
pub(super) struct JournalKept {
    json: Option<String>,
    refused: Arc<AtomicBool>,
}

impl JournalKept {
    /// True when `json` is what the store was last asked to keep and it did
    /// not refuse it.
    fn holds(&self, json: &str) -> bool {
        self.json.as_deref() == Some(json) && !self.refused.load(Ordering::Relaxed)
    }
}

/// The booster's closed facts go to the app's diagnostics log.
fn note_booster_fact(fact: std::fmt::Arguments<'_>) {
    crate::diagnostics::note(fact);
}

/// One diagnostics line for a journal the store did not keep. `place` names
/// the step; the cause is the store's error name, never the journal itself
/// (it holds the download address).
fn note_journal_unsaved(place: &str, reply: &DownloadStoreReply) {
    match reply {
        DownloadStoreReply::Saved => {}
        DownloadStoreReply::Error(error) => crate::diagnostics::note(format_args!(
            "downloads: boost journal not saved ({place}, store {})",
            error_name(*error)
        )),
        _ => crate::diagnostics::note(format_args!(
            "downloads: boost journal not saved ({place}, store answer unexpected)"
        )),
    }
}

/// Why a paused boosted download is started again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StartKind {
    /// The person pressed Resume.
    User,
    /// The 'download later' time has come.
    Scheduled,
    /// The download is picked up again after a restart.
    Restart,
}

impl StartKind {
    /// A start nobody is watching: it waits for a page view to read cookies
    /// from rather than start without them.
    fn automatic(self) -> bool {
        self != Self::User
    }
}

/// A started-again download waiting for the page's cookies and user agent.
pub(super) struct HeaderWait {
    kind: StartKind,
    since: Instant,
    last_try: Instant,
    in_flight: bool,
    /// The person pressed Resume while this start waited (T-1150): it then
    /// goes ahead without a page view's cookies instead of waiting for one.
    pressed: bool,
}

impl HeaderWait {
    /// A wait whose first attempt is due at once.
    fn new(kind: StartKind, now: Instant) -> Self {
        Self {
            kind,
            since: now,
            last_try: now.checked_sub(HEADERS_RETRY_EVERY).unwrap_or(now),
            in_flight: false,
            pressed: false,
        }
    }

    /// Nobody is watching this start: it waits for a page view to read
    /// cookies from rather than start without them.
    fn automatic(&self) -> bool {
        self.kind.automatic() && !self.pressed
    }

    /// The person pressed Resume. Returns true when a headers request must
    /// go out now (none is in flight and the next retry tick is not wanted).
    fn press(&mut self) -> bool {
        let first = !self.pressed;
        self.pressed = true;
        first && !self.in_flight
    }
}

/// How often a wait for a page view tries again.
const HEADERS_RETRY_EVERY: Duration = Duration::from_secs(5);
/// How long a restarted download waits for a page view before it stays paused.
const HEADERS_GIVE_UP_AFTER: Duration = Duration::from_secs(120);

/// What a wait for headers does at a tick.
#[derive(Debug, PartialEq, Eq)]
enum HeadersStep {
    Idle,
    Retry,
    GiveUp,
}

fn headers_step(wait: &HeaderWait, now: Instant) -> HeadersStep {
    if wait.in_flight {
        HeadersStep::Idle
    } else if now.saturating_duration_since(wait.since) >= HEADERS_GIVE_UP_AFTER {
        HeadersStep::GiveUp
    } else if now.saturating_duration_since(wait.last_try) >= HEADERS_RETRY_EVERY {
        HeadersStep::Retry
    } else {
        HeadersStep::Idle
    }
}

/// Where a job's cookies come from.
#[derive(Debug, PartialEq, Eq)]
enum HeaderChoice {
    /// Read just now from a page view of the profile.
    Fresh,
    /// The ones kept in memory since the takeover.
    Memory,
    /// None: start without cookies.
    NoCookies,
    /// None yet: wait for a page view.
    Wait,
}

/// `fresh`: a page view of the profile answered. `memory`: cookies are kept
/// from the takeover. `automatic`: nobody pressed Resume.
fn header_choice(fresh: bool, memory: bool, automatic: bool) -> HeaderChoice {
    if fresh {
        HeaderChoice::Fresh
    } else if memory {
        HeaderChoice::Memory
    } else if automatic {
        HeaderChoice::Wait
    } else {
        HeaderChoice::NoCookies
    }
}

/// What a restored download does once it is back.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum RestoreAction {
    Resume,
    StayPaused,
    Scheduled(i64),
}

/// A schedule not yet due is kept (it is the person's own pause); one that is
/// due, or none with no pause of the person's, continues; a pause the person
/// asked for with no schedule stays.
pub(super) fn restore_action(journal: &Journal, now: i64) -> RestoreAction {
    match journal.scheduled_at {
        Some(at) if at > now => RestoreAction::Scheduled(at),
        Some(_) => RestoreAction::Resume,
        None if journal.user_paused => RestoreAction::StayPaused,
        None => RestoreAction::Resume,
    }
}

impl BoostState {
    /// The latest journal with this download's own pause and schedule.
    fn current_journal(&self) -> Option<Journal> {
        let mut journal = self.journal.clone()?;
        journal.user_paused = self.user_paused;
        journal.scheduled_at = self.scheduled_at;
        Some(journal)
    }
}

impl Downloads {
    /// The booster service, started on first use. A start failure is noted
    /// and the download stays native.
    fn ensure_booster(&self) -> bool {
        if self.booster.borrow().is_some() {
            return true;
        }
        zephium_download_booster::set_diagnostics_sink(note_booster_fact);
        match Booster::start() {
            Ok(booster) => {
                *self.booster.borrow_mut() = Some(booster);
                true
            }
            Err(_) => {
                crate::diagnostics::note(format_args!("downloads: booster unavailable"));
                false
            }
        }
    }

    /// The profile's shared speed limit, kept current with its preference.
    fn boost_limit(&self, profile: ProfileId, kib_per_second: Option<u32>) -> RateLimit {
        let mut limits = self.boost_limits.borrow_mut();
        match limits.get(&profile) {
            Some(limit) => {
                limit.set(kib_per_second);
                limit.clone()
            }
            None => {
                let limit = RateLimit::new(kib_per_second);
                limits.insert(profile, limit.clone());
                limit
            }
        }
    }

    /// Called where the native transfer would be started. True when the
    /// booster is asked to take the download over: the destination reply
    /// stays held until the probe has answered.
    pub(super) fn boost_takeover(&self, id: DownloadId) -> bool {
        let facts = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return false;
            };
            #[cfg(target_os = "windows")]
            let view = transfer.boost_view.take();
            if transfer.cancelling
                || transfer.boosting
                || transfer.boost.is_some()
                || transfer.destination.is_none()
                || transfer.destination_reply.is_none()
            {
                return false;
            }
            let candidate = transfer.boost_candidate.clone();
            #[cfg(target_os = "macos")]
            let view = transfer
                .native
                .as_ref()
                .and_then(|native| unsafe { native.webView() });
            (transfer.partition, candidate, view)
        };
        let (partition, candidate, view) = facts;
        let profile = partition.profile();
        let preferences = if matches!(partition, Partition::Ephemeral(_)) {
            DownloadPreferences::default()
        } else {
            self.preferences
                .borrow()
                .get(&profile)
                .cloned()
                .unwrap_or_default()
        };
        let boosting_now = self
            .active
            .borrow()
            .values()
            .filter(|transfer| transfer.boost.is_some())
            .count();
        let proxy = crate::network::current();
        let socks = proxy
            .as_ref()
            .is_some_and(|proxy| matches!(proxy.kind, zephium_core::proxy::ProxyKind::Socks5));
        if let Err(reason) = boost_policy::admit(
            matches!(partition, Partition::Ephemeral(_)),
            &preferences,
            candidate.as_ref(),
            boosting_now,
            socks,
        ) {
            boost_policy::note_declined(reason);
            return false;
        }
        let Some(candidate) = candidate else {
            return false;
        };
        if !self.ensure_booster() {
            boost_policy::note_declined(DeclineReason::Busy);
            return false;
        }
        let (Some(view), Ok(url)) = (view, url::Url::parse(&candidate.url)) else {
            boost_policy::note_declined(DeclineReason::Network);
            return false;
        };
        let referer = page_address(&view).and_then(|page| referer_origin(&page));
        let now = Instant::now();
        let request = BoostRequest {
            url,
            cookie: None,
            user_agent: None,
            referer,
            proxy,
            expected_total: candidate.total,
            expected_mime: candidate.mime.clone(),
        };
        {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return false;
            };
            transfer.boosting = true;
            transfer.boost = Some(BoostState {
                request,
                journal: None,
                connections: 0,
                journal_saved: now,
                journal_kept: JournalKept::default(),
                probe_started: Some(now),
                user_paused: false,
                scheduled_at: None,
                wait: None,
            });
        }
        // One reply comes back for this request, also when it fails.
        self.work.set(self.work.get() + 1);
        let sender = self.sender.clone();
        let answer = move |headers: Option<BoostHeaders>| {
            let _ = sender.send(Message::BoostHeaders(id, headers));
        };
        platform::boost_headers(&view, &candidate.url, answer);
        true
    }

    /// The transfer is waiting for its probe and still holds its reply.
    fn probing(&self, id: DownloadId) -> bool {
        self.active.borrow().get(&id).is_some_and(|transfer| {
            transfer.boosting
                && !transfer.cancelling
                && transfer.destination.is_some()
                && transfer.destination_reply.is_some()
                && transfer
                    .boost
                    .as_ref()
                    .is_some_and(|boost| boost.probe_started.is_some())
        })
    }

    pub(super) fn boost_headers_ready(
        self: &Rc<Self>,
        id: DownloadId,
        headers: Option<BoostHeaders>,
    ) {
        // Fork (T-1013): headers asked for to start a download again.
        if self.waiting_for_headers(id) {
            self.boost_headers_for_job(id, headers);
            return;
        }
        if !self.probing(id) {
            return;
        }
        let Some(headers) = headers else {
            self.boost_fallback(id, DeclineReason::Network);
            return;
        };
        let request = {
            let mut active = self.active.borrow_mut();
            let Some(boost) = active
                .get_mut(&id)
                .and_then(|transfer| transfer.boost.as_mut())
            else {
                return;
            };
            boost.request.cookie = headers.cookie;
            boost.request.user_agent = headers.user_agent;
            boost.request.clone()
        };
        if self.booster.borrow().is_none() {
            self.boost_fallback(id, DeclineReason::Busy);
            return;
        }
        // Fork (T-1146): one line of the request's shape, never an address.
        crate::diagnostics::note(format_args!(
            "downloads: boost probe request ({})",
            request_shape(&request)
        ));
        self.send_probe(id, request);
    }

    /// Sends the booster's probe; the answer comes back as `BoostProbed`.
    fn send_probe(&self, id: DownloadId, request: BoostRequest) {
        // The booster answers exactly once, also when it stops first.
        self.work.set(self.work.get() + 1);
        let sender = self.sender.clone();
        if let Some(booster) = self.booster.borrow().as_ref() {
            booster.probe(request, move |verdict| {
                let _ = sender.send(Message::BoostProbed(id, verdict));
            });
        }
    }

    /// Fork (T-1146): a probe that failed on the network is tried once more
    /// without the page's cookie and referer, which a typed address can carry
    /// in a form a server or the request builder refuses. False when there
    /// was nothing to leave out, so the retry never repeats.
    fn probe_again_bare(self: &Rc<Self>, id: DownloadId) -> bool {
        if self.booster.borrow().is_none() {
            return false;
        }
        let request = {
            let mut active = self.active.borrow_mut();
            let Some(boost) = active
                .get_mut(&id)
                .and_then(|transfer| transfer.boost.as_mut())
            else {
                return false;
            };
            let Some(bare) = bare_request(&boost.request) else {
                return false;
            };
            boost.request = bare.clone();
            bare
        };
        crate::diagnostics::note(format_args!(
            "downloads: boost probe retried without page headers"
        ));
        self.send_probe(id, request);
        true
    }

    pub(super) fn boost_probed(self: &Rc<Self>, id: DownloadId, verdict: ProbeVerdict) {
        // Fork (T-1023): a direct download has no native transfer to fall back to.
        if self.direct_probing(id) {
            self.direct_probed(id, verdict);
            return;
        }
        if !self.probing(id) {
            return;
        }
        let (total, validator) = match verdict {
            ProbeVerdict::Boost { total, validator } => (total, validator),
            ProbeVerdict::Decline(reason) => {
                if matches!(reason, DeclineReason::Network) && self.probe_again_bare(id) {
                    return;
                }
                self.boost_fallback(id, reason);
                return;
            }
        };
        let url = self
            .active
            .borrow()
            .get(&id)
            .and_then(|transfer| transfer.boost.as_ref())
            .map(|boost| boost.request.url.to_string());
        let Some(url) = url else {
            return;
        };
        let journal = Journal {
            v: JOURNAL_VERSION,
            url,
            validator,
            total,
            parts: plan_parts(total, MAX_PARTS),
            user_paused: false,
            scheduled_at: None,
        };
        // A journal that cannot be kept could not be continued: the native
        // transfer keeps the download.
        let Some(json) = journal.to_json() else {
            self.boost_fallback(id, DeclineReason::Refused);
            return;
        };
        let taken = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return;
            };
            let Some(payload) = transfer.destination.as_ref().map(Destination::payload) else {
                return;
            };
            if transfer.boost.is_none() || transfer.destination_reply.is_none() {
                return;
            }
            let Some(reply) = transfer.destination_reply.take() else {
                return;
            };
            let Some(boost) = transfer.boost.as_mut() else {
                return;
            };
            let now = Instant::now();
            boost.probe_started = None;
            boost.journal = Some(journal.clone());
            boost.journal_saved = now;
            let request = boost.request.clone();
            // The native transfer is let go before the hand-over is answered,
            // so none of its late events can reach this download.
            let native = transfer.native.take();
            let delegate = transfer._delegate.take();
            transfer.record.state = DownloadState::Receiving;
            transfer.record.received = 0;
            transfer.record.total = Some(total);
            transfer.record.writer = None;
            transfer.record.writer_released = true;
            transfer.record.revision += 1;
            (
                transfer.partition,
                reply,
                transfer.on_started.take(),
                native,
                delegate,
                request,
                payload,
                journal,
                json,
            )
        };
        let (partition, reply, on_started, native, delegate, request, payload, journal, json) =
            taken;
        drop(delegate);
        drop(native);
        reply.finish_boosted();
        if let Some(started) = on_started {
            started();
        }
        self.persist(id);
        self.save_boost(partition, id, json);
        let parts = journal.parts.len();
        let kib = self
            .preferences
            .borrow()
            .get(&partition.profile())
            .and_then(|preferences| preferences.speed_limit_kib);
        let limit = self.boost_limit(partition.profile(), kib);
        let sender = self.sender.clone();
        let job = self.booster.borrow().as_ref().map(|booster| {
            booster.run(
                request,
                payload,
                journal,
                limit,
                Box::new(move |event| {
                    let _ = sender.send(Message::Boost(id, event));
                }),
            )
        });
        match job {
            Some(job) => {
                self.boost_jobs.borrow_mut().insert(id, job);
                crate::diagnostics::note(format_args!(
                    "downloads: boost took over (parts={parts})"
                ));
            }
            // The native transfer is already gone: nothing is left to run it.
            None => self.cancel(id, Some(DownloadError::Unavailable)),
        }
        self.ensure_timer();
        self.changed(partition.profile());
    }

    /// The booster will not take this download: the original response
    /// continues untouched.
    fn boost_fallback(self: &Rc<Self>, id: DownloadId, reason: DeclineReason) {
        if let Some(transfer) = self.active.borrow_mut().get_mut(&id) {
            transfer.boosting = false;
            transfer.boost = None;
        }
        boost_policy::note_declined(reason);
        self.start_native(id);
    }

    /// Probes that have waited too long fall back to the native transfer.
    pub(super) fn boost_tick(self: &Rc<Self>) {
        let now = Instant::now();
        let expired: Vec<_> = self
            .active
            .borrow()
            .iter()
            .filter(|(_, transfer)| {
                transfer.boosting
                    && transfer
                        .boost
                        .as_ref()
                        .and_then(|boost| boost.probe_started)
                        .is_some_and(|started| probe_expired(started, now))
            })
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            if self.probing(id) {
                self.boost_fallback(id, DeclineReason::Timeout);
            } else if let Some(transfer) = self.active.borrow_mut().get_mut(&id) {
                // Cancelled while probing: only the probe state is left.
                if let Some(boost) = transfer.boost.as_mut() {
                    boost.probe_started = None;
                }
            }
        }
        self.boost_retry_headers(now);
        self.boost_start_due(unix_now());
    }

    /// Downloads whose 'download later' time has come start again.
    fn boost_start_due(self: &Rc<Self>, now: i64) {
        let due: Vec<_> = self
            .active
            .borrow()
            .iter()
            .filter(|(_, transfer)| {
                transfer.record.state == DownloadState::Paused
                    && !transfer.cancelling
                    && transfer.boost.as_ref().is_some_and(|boost| {
                        boost.wait.is_none() && boost.scheduled_at.is_some_and(|at| at <= now)
                    })
            })
            .map(|(id, transfer)| (*id, transfer.partition))
            .collect();
        for (id, partition) in due {
            match self.boost_begin(partition, id, StartKind::Scheduled) {
                // The start is noted when its job runs.
                Ok(()) => {}
                // Too much work at the moment: the next tick tries again.
                Err(DownloadError::Capacity) => {}
                Err(error) => {
                    crate::diagnostics::note(format_args!(
                        "downloads: boost scheduled start failed ({})",
                        error_name(error)
                    ));
                    self.clear_schedule(id);
                }
            }
        }
    }

    /// Forgets the start time of a download that could not be started at it.
    fn clear_schedule(&self, id: DownloadId) {
        let saved = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return;
            };
            let partition = transfer.partition;
            let Some(boost) = transfer.boost.as_mut() else {
                return;
            };
            boost.scheduled_at = None;
            transfer.record.revision += 1;
            let json = boost
                .current_journal()
                .and_then(|journal| journal.to_json());
            (partition, json)
        };
        let (partition, json) = saved;
        if let Some(json) = json {
            self.save_boost(partition, id, json);
        }
        self.changed(partition.profile());
    }

    /// The booster runs (or probes) this download of `partition`'s profile.
    pub(super) fn is_boosted(&self, partition: Partition, id: DownloadId) -> bool {
        self.active.borrow().get(&id).is_some_and(|transfer| {
            same_owner(transfer.partition, partition) && transfer.boost.is_some()
        })
    }

    /// The person pauses a boosted download: its job stops and reports
    /// `Paused(User)`, which settles the state.
    pub(super) fn boost_pause(
        &self,
        partition: Partition,
        id: DownloadId,
    ) -> Result<(), DownloadError> {
        let mut active = self.active.borrow_mut();
        let transfer = active
            .get_mut(&id)
            .filter(|transfer| {
                same_owner(transfer.partition, partition)
                    && transfer.record.state == DownloadState::Receiving
                    && !transfer.cancelling
                    && !transfer.persisting_terminal
            })
            .ok_or(DownloadError::Invalid)?;
        let boost = transfer
            .boost
            .as_mut()
            .filter(|boost| boost.probe_started.is_none())
            .ok_or(DownloadError::Invalid)?;
        // Fork (T-1023): a single stream has no journal and cannot be continued.
        if boost.journal.is_none() {
            return Err(DownloadError::Unsupported);
        }
        let jobs = self.boost_jobs.borrow();
        let job = jobs.get(&id).ok_or(DownloadError::Invalid)?;
        job.pause();
        boost.user_paused = true;
        Ok(())
    }

    /// The person continues a paused boosted download.
    pub(super) fn boost_resume(
        self: &Rc<Self>,
        partition: Partition,
        id: DownloadId,
    ) -> Result<(), DownloadError> {
        self.boost_begin(partition, id, StartKind::User)
    }

    /// Starts a paused boosted download again. Fresh cookies and the user
    /// agent are read from a page view of the profile first (the page that
    /// started the download is not kept after the hand-over, and after a
    /// restart there is none); the job starts when they have arrived. A server
    /// that no longer accepts the cookies pauses the job again with an
    /// authentication error.
    pub(super) fn boost_begin(
        self: &Rc<Self>,
        partition: Partition,
        id: DownloadId,
        kind: StartKind,
    ) -> Result<(), DownloadError> {
        if self.work.get() >= MAX_BACKGROUND_WORK {
            return Err(DownloadError::Capacity);
        }
        let now = Instant::now();
        // Checked first: nothing changes when the booster cannot start.
        let ready = self.active.borrow().get(&id).is_some_and(|transfer| {
            same_owner(transfer.partition, partition)
                && transfer.record.state == DownloadState::Paused
                && !transfer.cancelling
                && !transfer.persisting_terminal
                && !transfer.deadline.expired(now)
                && transfer.destination.is_some()
                && transfer
                    .boost
                    .as_ref()
                    .is_some_and(|boost| boost.probe_started.is_none() && boost.journal.is_some())
        });
        if !ready || self.boost_jobs.borrow().contains_key(&id) {
            return Err(DownloadError::Invalid);
        }
        if !self.ensure_booster() {
            return Err(DownloadError::Unavailable);
        }
        {
            let mut active = self.active.borrow_mut();
            let boost = active
                .get_mut(&id)
                .and_then(|transfer| transfer.boost.as_mut())
                .ok_or(DownloadError::Invalid)?;
            // A start already waiting for its headers is not started twice.
            // A restored download waits for a page view; the person's Resume
            // stops that wait: it asks once more and starts without cookies
            // when no page view answers.
            if let Some(wait) = boost.wait.as_mut() {
                if kind != StartKind::User || !wait.press() {
                    return Ok(());
                }
            } else {
                boost.wait = Some(HeaderWait::new(kind, now));
            }
        }
        self.boost_fetch_headers(id);
        Ok(())
    }

    /// Asks a page view of the download's profile for cookies and the user
    /// agent; exactly one `BoostHeaders` message comes back, also when no view
    /// exists or the host is gone.
    fn boost_fetch_headers(&self, id: DownloadId) {
        let asked = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return;
            };
            let profile = transfer.partition.profile();
            let Some(boost) = transfer.boost.as_mut() else {
                return;
            };
            let Some(wait) = boost.wait.as_mut() else {
                return;
            };
            wait.in_flight = true;
            wait.last_try = Instant::now();
            (profile, boost.request.url.to_string())
        };
        let (profile, url) = asked;
        self.work.set(self.work.get() + 1);
        let answer = HeadersAnswer {
            id,
            sender: self.sender.clone(),
            sent: false,
        };
        // A host that cannot take the task drops it, and the unsent answer
        // reports no headers as it goes.
        let _ = crate::host::try_with(move |host| {
            host.boost_headers_for_profile(profile, &url, move |headers| answer.send(headers));
        });
    }

    /// A start is waiting for headers that are not here yet.
    fn waiting_for_headers(&self, id: DownloadId) -> bool {
        self.active.borrow().get(&id).is_some_and(|transfer| {
            transfer
                .boost
                .as_ref()
                .is_some_and(|boost| boost.wait.as_ref().is_some_and(|wait| wait.in_flight))
        })
    }

    /// The page's headers (or none) have arrived for a download about to
    /// start again: pick where its cookies come from, then start or wait on.
    fn boost_headers_for_job(self: &Rc<Self>, id: DownloadId, headers: Option<BoostHeaders>) {
        let go = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return;
            };
            let partition = transfer.partition;
            let Some(boost) = transfer.boost.as_mut() else {
                return;
            };
            let Some(wait) = boost.wait.as_mut() else {
                return;
            };
            wait.in_flight = false;
            let choice = header_choice(
                headers.is_some(),
                boost.request.cookie.is_some(),
                wait.automatic(),
            );
            match choice {
                HeaderChoice::Fresh => {
                    if let Some(headers) = headers {
                        boost.request.cookie = headers.cookie;
                        boost.request.user_agent = headers.user_agent;
                    }
                    Some(partition)
                }
                HeaderChoice::Memory | HeaderChoice::NoCookies => Some(partition),
                HeaderChoice::Wait => None,
            }
        };
        let Some(partition) = go else {
            // No page view yet: the next tick looks again.
            return;
        };
        match self.run_boost_job(partition, id) {
            Ok(()) => {}
            // Too much work at the moment: an unattended start looks again.
            Err(DownloadError::Capacity)
                if self
                    .active
                    .borrow()
                    .get(&id)
                    .and_then(|transfer| transfer.boost.as_ref())
                    .and_then(|boost| boost.wait.as_ref())
                    .is_some_and(HeaderWait::automatic) => {}
            Err(error) => {
                crate::diagnostics::note(format_args!(
                    "downloads: boost start failed ({})",
                    error_name(error)
                ));
                self.boost_stop_waiting(id, Some(error));
            }
        }
    }

    /// Ends a wait for headers: the download stays paused, with `error` when
    /// there is one, until the person starts it.
    fn boost_stop_waiting(&self, id: DownloadId, error: Option<DownloadError>) {
        let stopped = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return;
            };
            let partition = transfer.partition;
            let paused = transfer.record.state == DownloadState::Paused;
            let Some(boost) = transfer.boost.as_mut() else {
                return;
            };
            if boost.wait.take().is_none() {
                return;
            }
            // A start time that has passed does not start it again and again.
            let schedule_cleared = boost.scheduled_at.take().is_some();
            let json = if schedule_cleared {
                boost
                    .current_journal()
                    .and_then(|journal| journal.to_json())
            } else {
                None
            };
            if paused {
                if error.is_some() {
                    transfer.record.error = error;
                }
                // The person's start is theirs to repeat: no pause timeout.
                transfer.deadline =
                    DecisionDeadline::new(DecisionPhase::UserPaused, Instant::now());
                transfer.record.revision += 1;
            }
            (partition, paused, json)
        };
        let (partition, paused, json) = stopped;
        if let Some(json) = json {
            self.save_boost(partition, id, json);
        }
        if paused {
            self.persist(id);
            self.changed(partition.profile());
        }
    }

    /// Looks again for a page view for restarted downloads that found none,
    /// and gives up on them after two minutes.
    fn boost_retry_headers(&self, now: Instant) {
        let steps: Vec<_> = self
            .active
            .borrow()
            .iter()
            .filter_map(|(id, transfer)| {
                let wait = transfer.boost.as_ref()?.wait.as_ref()?;
                match headers_step(wait, now) {
                    HeadersStep::Idle => None,
                    step => Some((*id, step)),
                }
            })
            .collect();
        for (id, step) in steps {
            match step {
                HeadersStep::Retry => {
                    if self.work.get() < MAX_BACKGROUND_WORK {
                        self.boost_fetch_headers(id);
                    }
                }
                HeadersStep::GiveUp => {
                    crate::diagnostics::note(format_args!(
                        "downloads: boost start gave up (no page view)"
                    ));
                    self.boost_stop_waiting(id, Some(DownloadError::ConnectionLost));
                }
                HeadersStep::Idle => {}
            }
        }
    }

    /// Starts a new job for a paused boosted download from its journal, with
    /// the headers its request holds now.
    fn run_boost_job(
        self: &Rc<Self>,
        partition: Partition,
        id: DownloadId,
    ) -> Result<(), DownloadError> {
        if self.work.get() >= MAX_BACKGROUND_WORK {
            return Err(DownloadError::Capacity);
        }
        if self.boost_jobs.borrow().contains_key(&id) {
            return Err(DownloadError::Invalid);
        }
        let now = Instant::now();
        let ready = self.active.borrow().get(&id).is_some_and(|transfer| {
            same_owner(transfer.partition, partition)
                && transfer.record.state == DownloadState::Paused
                && !transfer.cancelling
                && !transfer.persisting_terminal
                && transfer.destination.is_some()
                && transfer
                    .boost
                    .as_ref()
                    .is_some_and(|boost| boost.probe_started.is_none() && boost.journal.is_some())
        });
        if !ready {
            return Err(DownloadError::Invalid);
        }
        if !self.ensure_booster() {
            return Err(DownloadError::Unavailable);
        }
        let (request, payload, journal, json, kind) = {
            let mut active = self.active.borrow_mut();
            let transfer = active.get_mut(&id).ok_or(DownloadError::Invalid)?;
            let payload = transfer
                .destination
                .as_ref()
                .map(Destination::payload)
                .ok_or(DownloadError::Invalid)?;
            let boost = transfer.boost.as_mut().ok_or(DownloadError::Invalid)?;
            let kind = boost.wait.take().map_or(StartKind::User, |wait| wait.kind);
            let mut journal = boost.journal.clone().ok_or(DownloadError::Invalid)?;
            boost.user_paused = false;
            boost.scheduled_at = None;
            boost.journal_saved = now;
            journal.user_paused = false;
            journal.scheduled_at = None;
            boost.journal = Some(journal.clone());
            let request = boost.request.clone();
            let json = journal.to_json();
            transfer.record.state = DownloadState::Receiving;
            transfer.record.error = None;
            transfer.record.revision += 1;
            (request, payload, journal, json, kind)
        };
        let kib = if matches!(partition, Partition::Ephemeral(_)) {
            None
        } else {
            self.preferences
                .borrow()
                .get(&partition.profile())
                .and_then(|preferences| preferences.speed_limit_kib)
        };
        let limit = self.boost_limit(partition.profile(), kib);
        let sender = self.sender.clone();
        let job = self.booster.borrow().as_ref().map(|booster| {
            booster.run(
                request,
                payload,
                journal,
                limit,
                Box::new(move |event| {
                    let _ = sender.send(Message::Boost(id, event));
                }),
            )
        });
        match job {
            Some(job) => {
                self.boost_jobs.borrow_mut().insert(id, job);
            }
            // Cannot happen after `ensure_booster`; nothing could run it.
            None => {
                self.cancel(id, Some(DownloadError::Unavailable));
                return Err(DownloadError::Unavailable);
            }
        }
        crate::diagnostics::note(format_args!(
            "downloads: {}",
            match kind {
                StartKind::User => "boost resumed",
                StartKind::Scheduled => "boost started as scheduled",
                StartKind::Restart => "boost resumed after restart",
            }
        ));
        self.persist(id);
        if let Some(json) = json {
            self.save_boost(partition, id, json);
        }
        self.ensure_timer();
        self.changed(partition.profile());
        Ok(())
    }

    /// 'Download later': a boosted download stops now and starts again at
    /// `at` (unix seconds). A running download is paused first.
    pub(super) fn boost_later(
        self: &Rc<Self>,
        partition: Partition,
        id: DownloadId,
        at: i64,
    ) -> Result<(), DownloadError> {
        if !later_allowed(at, unix_now()) {
            return Err(DownloadError::Invalid);
        }
        let (paused_now, json) = {
            let mut active = self.active.borrow_mut();
            let transfer = active
                .get_mut(&id)
                .filter(|transfer| {
                    same_owner(transfer.partition, partition)
                        && matches!(
                            transfer.record.state,
                            DownloadState::Receiving | DownloadState::Paused
                        )
                        && !transfer.cancelling
                        && !transfer.persisting_terminal
                })
                .ok_or(DownloadError::Invalid)?;
            let paused_now = transfer.record.state == DownloadState::Paused;
            let boost = transfer
                .boost
                .as_mut()
                .filter(|boost| boost.probe_started.is_none() && boost.journal.is_some())
                .ok_or(DownloadError::Invalid)?;
            if !paused_now {
                let jobs = self.boost_jobs.borrow();
                jobs.get(&id).ok_or(DownloadError::Invalid)?.pause();
            }
            boost.scheduled_at = Some(at);
            boost.user_paused = true;
            // A start that waits for its headers gives way to the schedule.
            boost.wait = None;
            let json = boost
                .current_journal()
                .and_then(|journal| journal.to_json());
            if paused_now {
                // A schedule is the person's wish: the pause no longer
                // times out like an interruption.
                transfer.deadline =
                    DecisionDeadline::new(DecisionPhase::UserPaused, Instant::now());
                transfer.record.error = None;
            }
            transfer.record.revision += 1;
            (paused_now, json)
        };
        if paused_now {
            self.persist(id);
        }
        if let Some(json) = json {
            self.save_boost(partition, id, json);
        }
        self.changed(partition.profile());
        Ok(())
    }

    /// The download as the frame sees it, with the booster's connections
    /// and start time when it runs the download.
    pub(super) fn view_of(&self, record: &DownloadRecord) -> DownloadView {
        let mut view = record.view();
        if let Some(transfer) = self.active.borrow().get(&record.id) {
            apply_boost(&mut view, transfer.boost.as_ref());
        }
        view
    }

    /// A changed speed limit reaches the running jobs of the profile at once.
    pub(super) fn boost_limit_changed(&self, profile: ProfileId, kib_per_second: Option<u32>) {
        follow_limit(&mut self.boost_limits.borrow_mut(), profile, kib_per_second);
    }

    pub(super) fn boost_event(self: &Rc<Self>, id: DownloadId, event: JobEvent) {
        if !self.boost_jobs.borrow().contains_key(&id) {
            // A cancelled job's last events: nothing is left to update.
            return;
        }
        let running = self.active.borrow().get(&id).is_some_and(|transfer| {
            transfer.boost.is_some()
                && !transfer.cancelling
                && !transfer.persisting_terminal
                && transfer.record.state == DownloadState::Receiving
        });
        if !running {
            return;
        }
        match event {
            JobEvent::Progress {
                received,
                total,
                connections,
            } => {
                let profile = {
                    let mut active = self.active.borrow_mut();
                    let Some(transfer) = active.get_mut(&id) else {
                        return;
                    };
                    // A single stream of unknown length reports a total of zero.
                    let mut moved = transfer
                        .record
                        .update_progress(received, progress_total(total));
                    if let Some(boost) = transfer.boost.as_mut() {
                        if boost.connections != connections {
                            boost.connections = connections;
                            moved = true;
                        }
                    }
                    moved.then(|| transfer.partition.profile())
                };
                if let Some(profile) = profile {
                    self.changed(profile);
                }
            }
            JobEvent::Journal(journal) => {
                let save = {
                    let mut active = self.active.borrow_mut();
                    let Some(transfer) = active.get_mut(&id) else {
                        return;
                    };
                    let partition = transfer.partition;
                    let Some(boost) = transfer.boost.as_mut() else {
                        return;
                    };
                    boost.journal = Some(journal);
                    let now = Instant::now();
                    if journal_save_due(boost.journal_saved, now) {
                        boost.journal_saved = now;
                        boost
                            .current_journal()
                            .and_then(|journal| journal.to_json())
                            .map(|json| (partition, json))
                    } else {
                        None
                    }
                };
                if let Some((partition, json)) = save {
                    self.save_boost(partition, id, json);
                }
            }
            JobEvent::Paused(reason) => {
                // The job has ended; a resume starts a new one.
                let job = self.boost_jobs.borrow_mut().remove(&id);
                drop(job);
                let (state, error) = pause_state(reason);
                let saved = {
                    let mut active = self.active.borrow_mut();
                    let Some(transfer) = active.get_mut(&id) else {
                        return;
                    };
                    let scheduled = transfer
                        .boost
                        .as_ref()
                        .is_some_and(|boost| boost.scheduled_at.is_some());
                    transfer.record.state = state;
                    transfer.record.error = error;
                    transfer.deadline = DecisionDeadline::new(
                        if reason == PauseReason::User || scheduled {
                            DecisionPhase::UserPaused
                        } else {
                            DecisionPhase::ResumableInterruption
                        },
                        Instant::now(),
                    );
                    transfer.record.revision += 1;
                    let partition = transfer.partition;
                    let json = transfer.boost.as_mut().and_then(|boost| {
                        boost.connections = 0;
                        boost.user_paused = reason == PauseReason::User;
                        boost.journal_saved = Instant::now();
                        boost
                            .current_journal()
                            .and_then(|journal| journal.to_json())
                    });
                    (partition, json)
                };
                let (partition, json) = saved;
                self.persist(id);
                if let Some(json) = json {
                    self.save_boost(partition, id, json);
                }
                crate::diagnostics::note(format_args!(
                    "downloads: boost paused ({})",
                    pause_name(reason)
                ));
                self.changed(partition.profile());
            }
            JobEvent::Finished { bytes } => {
                let job = self.boost_jobs.borrow_mut().remove(&id);
                drop(job);
                if let Some(partition) = self.end_boost(id) {
                    self.clear_boost(partition, id);
                }
                crate::diagnostics::note(format_args!("downloads: boost finished"));
                self.transfer_finished(id, Some(bytes));
            }
            JobEvent::Failed(error) => {
                let job = self.boost_jobs.borrow_mut().remove(&id);
                drop(job);
                if let Some(partition) = self.end_boost(id) {
                    self.clear_boost(partition, id);
                }
                crate::diagnostics::note(format_args!(
                    "downloads: boost failed ({})",
                    error_name(error)
                ));
                self.cancel(id, Some(error));
            }
        }
    }

    /// Forgets the booster state of a download whose job has ended; its
    /// partition when it had one.
    fn end_boost(&self, id: DownloadId) -> Option<Partition> {
        let mut active = self.active.borrow_mut();
        let transfer = active.get_mut(&id)?;
        transfer.boost.take().map(|_| transfer.partition)
    }

    /// Ends the booster's part of a download that reached its end: its job is
    /// cancelled and its journal deleted. The returned job, if one still ran,
    /// must be waited for before the payload is deleted.
    pub(super) fn boost_terminal(&self, id: DownloadId) -> Option<JobHandle> {
        let job = self.boost_jobs.borrow_mut().remove(&id);
        if let Some(partition) = self.end_boost(id) {
            self.clear_boost(partition, id);
        }
        job
    }

    /// Stops every running job, as when the WebView2 runtime exits.
    #[cfg(target_os = "windows")]
    pub(super) fn stop_boost_jobs(&self) {
        let jobs: Vec<_> = self.boost_jobs.borrow_mut().drain().collect();
        for (_, job) in jobs {
            job.cancel();
        }
    }

    /// Deletes the payload once the cancelled job has closed it (bounded), on
    /// the cleanup worker.
    pub(super) fn cleanup_after_job(&self, destination: Destination, job: JobHandle) {
        let stopped = job.stop();
        self.work.set(self.work.get() + 1);
        let sender = self.sender.clone();
        if std::thread::Builder::new()
            .name("zephium-download-cleanup".into())
            .spawn(move || {
                if !stopped.wait(JOB_CLOSE_WAIT) {
                    crate::diagnostics::note(format_args!(
                        "downloads: boost job still open at cleanup"
                    ));
                }
                drop(destination);
                let _ = sender.send(Message::Cleaned);
            })
            .is_err()
        {
            self.work.set(self.work.get() - 1);
        }
    }

    /// Fork (T-1134): at quit, a boosted download that can continue after a
    /// restart is not cancelled (that deleted its staging folder and journal
    /// and made the restore fail with `missing_file`). Its job is stopped, its
    /// newest journal saved, and its staging folder and payload are left in
    /// place; the row stays live in the store for the next start to adopt.
    /// True when the download was kept; false leaves it to the normal cancel.
    #[cfg(target_os = "windows")]
    pub(super) fn boost_keep_for_restart(&self, id: DownloadId) -> bool {
        let (profile, json, kept) = {
            let active = self.active.borrow();
            let Some(transfer) = active.get(&id).filter(|transfer| transfer.boost.is_some()) else {
                // Not a boosted download: nothing to keep.
                return false;
            };
            let refusal = transfer.boost.as_ref().and_then(|boost| {
                keep_refusal(
                    profile_owned(transfer.partition),
                    transfer.record.state,
                    transfer.native.is_some() || transfer.destination_reply.is_some(),
                    transfer.cancelling || transfer.persisting_terminal,
                    // The staging folder is what the next start continues
                    // from: the open destination while it lives, otherwise
                    // the folder its record names.
                    transfer.destination.is_some() || transfer.record.staging.is_some(),
                    boost.probe_started.is_some(),
                    boost.journal.is_some(),
                )
            });
            if let Some(reason) = refusal {
                crate::diagnostics::note(format_args!(
                    "downloads: boost not kept at quit ({reason})"
                ));
                return false;
            }
            let json = transfer
                .boost
                .as_ref()
                .and_then(|boost| boost.current_journal())
                .and_then(|journal| journal.to_json());
            let Some(json) = json else {
                crate::diagnostics::note(format_args!(
                    "downloads: boost not kept at quit (journal_json)"
                ));
                return false;
            };
            // Fork (T-1151): a journal the store already holds (saved at the
            // pause or by the last periodic save) is not written again.
            let kept = transfer
                .boost
                .as_ref()
                .is_some_and(|boost| boost.journal_kept.holds(&json));
            (transfer.partition.profile(), json, kept)
        };
        self.release_site(id);
        let Some(mut transfer) = self.active.borrow_mut().remove(&id) else {
            return false;
        };
        let destination = transfer.destination.take();
        let on_started = transfer.on_started.take();
        drop(transfer);
        if let Some(started) = on_started {
            started();
        }
        // The newest journal is written before the store closes: quitting
        // waits for this reply.
        if !kept {
            self.work.set(self.work.get() + 1);
            let sender = self.sender.clone();
            if !self.store.download_call(
                profile,
                DownloadStoreCall::SaveBoost { id, journal: json },
                Box::new(move |reply| {
                    note_journal_unsaved("quit", &reply);
                    let _ = sender.send(Message::Cleaned);
                }),
            ) {
                self.work.set(self.work.get() - 1);
                crate::diagnostics::note(format_args!(
                    "downloads: boost journal not saved (quit, store queue refused)"
                ));
            }
        }
        // The job stops writing; the staging folder is left behind on
        // purpose, so dropping its destination deletes nothing.
        let job = self.boost_jobs.borrow_mut().remove(&id);
        if let Some(destination) = destination {
            destination.abandon();
        }
        if let Some(job) = job {
            let stopped = job.stop();
            self.work.set(self.work.get() + 1);
            let sender = self.sender.clone();
            if std::thread::Builder::new()
                .name("zephium-download-cleanup".into())
                .spawn(move || {
                    if !stopped.wait(JOB_CLOSE_WAIT) {
                        crate::diagnostics::note(format_args!(
                            "downloads: boost job still open at quit"
                        ));
                    }
                    let _ = sender.send(Message::Cleaned);
                })
                .is_err()
            {
                self.work.set(self.work.get() - 1);
            }
        }
        crate::diagnostics::note(format_args!("downloads: boost kept for restart"));
        true
    }

    /// Other hosts keep nothing: the download is cancelled at quit.
    #[cfg(not(target_os = "windows"))]
    pub(super) fn boost_keep_for_restart(&self, _id: DownloadId) -> bool {
        false
    }

    fn save_boost(&self, partition: Partition, id: DownloadId, journal: String) {
        if matches!(partition, Partition::Ephemeral(_)) {
            return;
        }
        let refused = Arc::new(AtomicBool::new(false));
        let reply_refused = refused.clone();
        let text = journal.clone();
        let sent = self.store.download_call(
            partition.profile(),
            DownloadStoreCall::SaveBoost { id, journal },
            Box::new(move |reply| {
                if !matches!(reply, DownloadStoreReply::Saved) {
                    reply_refused.store(true, Ordering::Relaxed);
                    note_journal_unsaved("save", &reply);
                }
            }),
        );
        if !sent {
            crate::diagnostics::note(format_args!(
                "downloads: boost journal not saved (save, store queue refused)"
            ));
            return;
        }
        // Remember what the store holds, so quitting does not write it again.
        if let Ok(mut active) = self.active.try_borrow_mut() {
            if let Some(boost) = active
                .get_mut(&id)
                .and_then(|transfer| transfer.boost.as_mut())
            {
                boost.journal_kept = JournalKept {
                    json: Some(text),
                    refused,
                };
            }
        }
    }

    pub(super) fn clear_boost(&self, partition: Partition, id: DownloadId) {
        if matches!(partition, Partition::Ephemeral(_)) {
            return;
        }
        let _ = self.store.download_call(
            partition.profile(),
            DownloadStoreCall::ClearBoost(id),
            Box::new(|_| {}),
        );
    }
}

impl Downloads {
    /// Fork (T-1013): puts a download that was adopted after a restart back
    /// among the active ones, paused, with its reopened staging folder. It
    /// then stays paused, waits for its start time, or starts at once as soon
    /// as a page view of its profile can give it cookies.
    pub(super) fn restore_boost(
        self: &Rc<Self>,
        profile: ProfileId,
        mut record: DownloadRecord,
        journal: Journal,
        url: url::Url,
        destination: Destination,
    ) {
        let id = record.id;
        let action = restore_action(&journal, unix_now());
        let now = Instant::now();
        record.state = DownloadState::Paused;
        record.error = None;
        record.writer = None;
        record.writer_released = true;
        record.total = Some(journal.total);
        record.received = journal.received().min(journal.total);
        record.revision = record.revision.saturating_add(1);
        let (user_paused, scheduled_at, wait, note) = match action {
            RestoreAction::Resume => (
                false,
                None,
                Some(HeaderWait::new(StartKind::Restart, now)),
                // Noted when the job runs.
                None,
            ),
            RestoreAction::StayPaused => {
                (true, None, None, Some("downloads: boost restored paused"))
            }
            RestoreAction::Scheduled(at) => (
                true,
                Some(at),
                None,
                Some("downloads: boost restored paused"),
            ),
        };
        // Cookies are never kept in the journal: the request starts without
        // and gets them from a page view when the job starts.
        let request = BoostRequest {
            url,
            cookie: None,
            user_agent: None,
            referer: None,
            proxy: crate::network::current(),
            expected_total: Some(journal.total),
            expected_mime: None,
        };
        let mut transfer = Transfer::restored(Partition::Persistent(profile), record, destination);
        transfer.boost = Some(BoostState {
            request,
            journal: Some(journal),
            connections: 0,
            journal_saved: now,
            journal_kept: JournalKept::default(),
            probe_started: None,
            user_paused,
            scheduled_at,
            wait,
        });
        self.active.borrow_mut().insert(id, transfer);
        if let Some(note) = note {
            crate::diagnostics::note(format_args!("{note}"));
        }
        self.ensure_timer();
        self.changed(profile);
    }
}

/// Fork (T-1023): a download Zephium itself asks for, such as a video the
/// page plays from one plain file. The page's own transfer is not involved:
/// the booster runs the whole download. Debug prints nothing of it: the
/// address and cookies are private.
pub(in crate::host) struct DirectDownload<S = Source> {
    pub url: String,
    pub filename: String,
    /// Read from the page inside this module (the type is not shared).
    pub(super) headers: BoostHeaders,
    pub referer: Option<String>,
    pub source: S,
}

impl<S> fmt::Debug for DirectDownload<S> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DirectDownload { .. }")
    }
}

impl DirectDownload {
    /// A direct download without the page's cookies; they are added where the
    /// page's view is read.
    pub(in crate::host) fn new(
        url: String,
        filename: String,
        referer: Option<String>,
        source: Source,
    ) -> Self {
        Self {
            url,
            filename,
            headers: BoostHeaders::default(),
            referer,
            source,
        }
    }
}

/// What a direct download does when the server will not be boosted.
#[derive(Debug, PartialEq, Eq)]
enum DirectPlan {
    /// One plain stream, without a journal: it cannot be continued.
    Single,
    /// The download ends with this error; a direct download has no native
    /// transfer to fall back to.
    Refuse(DownloadError),
}

fn direct_fallback(reason: DeclineReason) -> DirectPlan {
    match reason {
        // The server answered, only not in parts: the file is still good.
        DeclineReason::NoRanges | DeclineReason::NoValidator | DeclineReason::Small => {
            DirectPlan::Single
        }
        DeclineReason::Refused | DeclineReason::Mismatch | DeclineReason::Scheme => {
            DirectPlan::Refuse(DownloadError::Server)
        }
        DeclineReason::Timeout
        | DeclineReason::Network
        | DeclineReason::Private
        | DeclineReason::Off
        | DeclineReason::Busy
        | DeclineReason::Proxy => DirectPlan::Refuse(DownloadError::Network),
    }
}

/// The first reason a direct download is not admitted, as a closed word.
fn direct_refusal(
    stopping: bool,
    retired: bool,
    private: bool,
    active: usize,
    work: usize,
    source_live: bool,
) -> Option<&'static str> {
    if stopping {
        Some("stopping")
    } else if retired {
        Some("retired")
    } else if private {
        Some("private")
    } else if active >= MAX_ACTIVE_DOWNLOADS || work >= MAX_BACKGROUND_WORK {
        Some("capacity")
    } else if !source_live {
        Some("unavailable")
    } else {
        None
    }
}

fn note_direct_refused(reason: &str) {
    crate::diagnostics::note(format_args!(
        "downloads: direct download refused ({reason})"
    ));
}

/// A progress total of zero means the server did not say.
fn progress_total(total: u64) -> Option<u64> {
    (total > 0).then_some(total)
}

impl Downloads {
    /// Fork (T-1023): starts a download Zephium itself asked for. It asks
    /// where to save like 'Save as...', then the booster runs it, in parts
    /// when the server allows and in one stream when it does not.
    pub(in crate::host) fn start_direct(
        self: &Rc<Self>,
        partition: Partition,
        direct: DirectDownload,
    ) {
        let DirectDownload {
            url,
            filename,
            headers,
            referer,
            source,
        } = direct;
        let profile = partition.profile();
        if let Some(reason) = direct_refusal(
            self.stopping.get(),
            self.retired.borrow().contains(&profile),
            matches!(partition, Partition::Ephemeral(_)),
            self.active.borrow().len(),
            self.work.get(),
            source.live(),
        ) {
            note_direct_refused(reason);
            return;
        }
        let Some(candidate) = boost_policy::candidate(&url, None, None) else {
            note_direct_refused("address");
            return;
        };
        let Some(parsed) = url::Url::parse(&candidate.url).ok() else {
            note_direct_refused("address");
            return;
        };
        let Some(origin) = PageOrigin::from_url(&parsed).ok() else {
            note_direct_refused("address");
            return;
        };
        // The same question a menu's 'Save as...' asks of a site.
        let site = match self.site_admission(profile, None, &origin, true) {
            super::site::SiteAdmission::Refuse => {
                note_direct_refused("site");
                return;
            }
            super::site::SiteAdmission::Open => None,
            super::site::SiteAdmission::Hold(hold) => Some(hold),
        };
        let id = DownloadId::generate();
        let record = DownloadRecord {
            id,
            session: self.session,
            revision: 1,
            created_at: unix_now(),
            filename: safe_filename(&filename),
            source: origin.as_str().into(),
            source_is_context: false,
            state: DownloadState::Pending,
            received: 0,
            total: None,
            error: None,
            destination: None,
            staging: None,
            staging_identity: None,
            identity: None,
            writer: None,
            writer_released: true,
            insecure: false,
        };
        let request = BoostRequest {
            url: parsed,
            cookie: headers.cookie,
            user_agent: headers.user_agent,
            // Only the page's origin is ever sent.
            referer: referer.and_then(|page| referer_origin(&page)),
            proxy: crate::network::current(),
            expected_total: None,
            expected_mime: None,
        };
        let mut transfer = Transfer::admitted(partition, record, None, source, None, None, site);
        transfer.direct = true;
        transfer.boost = Some(BoostState {
            request,
            journal: None,
            connections: 0,
            journal_saved: Instant::now(),
            journal_kept: JournalKept::default(),
            probe_started: None,
            user_paused: false,
            scheduled_at: None,
            wait: None,
        });
        self.active.borrow_mut().insert(id, transfer);
        self.changed(profile);
        self.ensure_recovery(partition);
        // The destination is chosen from the next tick on, never from inside
        // this call.
        self.work.set(self.work.get() + 1);
        let cached = self.preferences.borrow().get(&profile).cloned();
        match cached {
            Some(preferences) => {
                let _ = self.sender.send(Message::Preferences(
                    id,
                    DownloadStoreReply::Preferences(preferences),
                ));
            }
            None => {
                let sender = self.sender.clone();
                if !self.store.download_call(
                    profile,
                    DownloadStoreCall::Preferences,
                    Box::new(move |reply| {
                        let _ = sender.send(Message::Preferences(id, reply));
                    }),
                ) {
                    let _ = self.sender.send(Message::Preferences(
                        id,
                        DownloadStoreReply::Error(DownloadError::Storage),
                    ));
                }
            }
        }
        self.ensure_timer();
        if self.timer.borrow().is_none() {
            self.cancel(id, Some(DownloadError::Unavailable));
        }
    }

    /// Called where a native transfer would be started. True when this is a
    /// direct download, which is the booster's alone: it is probed, or run in
    /// one stream when the person switched the booster off.
    pub(super) fn direct_takeover(self: &Rc<Self>, id: DownloadId) -> bool {
        let (ready, booster_off) = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id).filter(|transfer| transfer.direct) else {
                return false;
            };
            // Every save of a running direct download comes back here too.
            let ready = transfer.record.state == DownloadState::Pending
                && !transfer.cancelling
                && !transfer.persisting_terminal
                && !transfer.boosting
                && transfer.destination.is_some()
                && transfer.boost.is_some();
            if ready {
                transfer.boosting = true;
            }
            let booster_off = self
                .preferences
                .borrow()
                .get(&transfer.partition.profile())
                .is_some_and(|preferences| preferences.booster_off);
            (ready, booster_off)
        };
        if !ready {
            return true;
        }
        if !self.ensure_booster() {
            self.cancel(id, Some(DownloadError::Unavailable));
            return true;
        }
        if booster_off {
            self.direct_run(id, None);
            return true;
        }
        let request = self
            .active
            .borrow()
            .get(&id)
            .and_then(|transfer| transfer.boost.as_ref())
            .map(|boost| boost.request.clone());
        let Some(request) = request else {
            self.cancel(id, Some(DownloadError::Unavailable));
            return true;
        };
        // The booster answers exactly once, also when it stops first.
        self.work.set(self.work.get() + 1);
        let sender = self.sender.clone();
        if let Some(booster) = self.booster.borrow().as_ref() {
            booster.probe(request, move |verdict| {
                let _ = sender.send(Message::BoostProbed(id, verdict));
            });
        }
        true
    }

    /// The direct download waits for its probe's answer.
    pub(super) fn direct_probing(&self, id: DownloadId) -> bool {
        self.active.borrow().get(&id).is_some_and(|transfer| {
            transfer.direct
                && transfer.boosting
                && transfer.record.state == DownloadState::Pending
                && !transfer.cancelling
                && !transfer.persisting_terminal
                && transfer.destination.is_some()
                && transfer.boost.is_some()
        }) && !self.boost_jobs.borrow().contains_key(&id)
    }

    pub(super) fn direct_probed(self: &Rc<Self>, id: DownloadId, verdict: ProbeVerdict) {
        let (total, validator) = match verdict {
            ProbeVerdict::Boost { total, validator } => (total, validator),
            ProbeVerdict::Decline(reason) => {
                boost_policy::note_declined(reason);
                match direct_fallback(reason) {
                    DirectPlan::Single => {
                        crate::diagnostics::note(format_args!("downloads: direct download single"));
                        self.direct_run(id, None);
                    }
                    DirectPlan::Refuse(error) => self.cancel(id, Some(error)),
                }
                return;
            }
        };
        let url = self
            .active
            .borrow()
            .get(&id)
            .and_then(|transfer| transfer.boost.as_ref())
            .map(|boost| boost.request.url.to_string());
        let Some(url) = url else {
            return;
        };
        let journal = Journal {
            v: JOURNAL_VERSION,
            url,
            validator,
            total,
            parts: plan_parts(total, MAX_PARTS),
            user_paused: false,
            scheduled_at: None,
        };
        // A journal that cannot be kept could not be continued: one plain
        // stream does the same work.
        match journal.to_json() {
            Some(json) => self.direct_run(id, Some((journal, json))),
            None => {
                crate::diagnostics::note(format_args!("downloads: direct download single"));
                self.direct_run(id, None);
            }
        }
    }

    /// Starts the booster's job of a direct download whose destination is
    /// saved: in parts from `journal`, or in one stream without one.
    fn direct_run(self: &Rc<Self>, id: DownloadId, journal: Option<(Journal, String)>) {
        let taken = {
            let mut active = self.active.borrow_mut();
            let Some(transfer) = active.get_mut(&id) else {
                return;
            };
            let Some(payload) = transfer.destination.as_ref().map(Destination::payload) else {
                return;
            };
            if transfer.cancelling
                || transfer.persisting_terminal
                || transfer.record.state != DownloadState::Pending
            {
                return;
            }
            let Some(boost) = transfer.boost.as_mut() else {
                return;
            };
            boost.probe_started = None;
            boost.journal_saved = Instant::now();
            boost.journal = journal.as_ref().map(|(journal, _)| journal.clone());
            let request = boost.request.clone();
            transfer.record.state = DownloadState::Receiving;
            transfer.record.received = 0;
            transfer.record.total = journal.as_ref().map(|(journal, _)| journal.total);
            transfer.record.revision += 1;
            (transfer.partition, request, payload)
        };
        let (partition, request, payload) = taken;
        self.persist(id);
        let kib = self
            .preferences
            .borrow()
            .get(&partition.profile())
            .and_then(|preferences| preferences.speed_limit_kib);
        let limit = self.boost_limit(partition.profile(), kib);
        let sender = self.sender.clone();
        let events: Box<dyn Fn(JobEvent) + Send + Sync> = Box::new(move |event| {
            let _ = sender.send(Message::Boost(id, event));
        });
        let boosted = journal.is_some();
        let service = self.booster.borrow();
        let job = service.as_ref().map(|booster| match journal {
            Some((journal, json)) => {
                self.save_boost(partition, id, json);
                booster.run(request, payload, journal, limit, events)
            }
            None => booster.run_single(request, payload, limit, events),
        });
        drop(service);
        match job {
            Some(job) => {
                self.boost_jobs.borrow_mut().insert(id, job);
                crate::diagnostics::note(format_args!(
                    "downloads: direct download started ({})",
                    if boosted { "boosted" } else { "single" }
                ));
            }
            None => self.cancel(id, Some(DownloadError::Unavailable)),
        }
        self.ensure_timer();
        self.changed(partition.profile());
    }
}

impl Transfer {
    /// The download as the frame sees it.
    pub(super) fn view(&self) -> DownloadView {
        let mut view = self.record.view();
        apply_boost(&mut view, self.boost.as_ref());
        view
    }

    /// A boosted download taken back after a restart: no native transfer, no
    /// page, its destination already reopened. A pause of the person's own
    /// kind never times out.
    fn restored(partition: Partition, record: DownloadRecord, destination: Destination) -> Self {
        Self {
            partition,
            record,
            native: None,
            _delegate: None,
            source: None,
            destination_reply: None,
            destination: Some(destination),
            panel: None,
            panel_lease: None,
            picker_preferences: None,
            on_started: None,
            authorized: true,
            cancelling: false,
            persisting_terminal: false,
            kept: false,
            user_pausing: false,
            #[cfg(target_os = "macos")]
            name: None,
            #[cfg(target_os = "macos")]
            resume: None,
            #[cfg(target_os = "macos")]
            resuming: false,
            site: None,
            confirmed: false,
            deadline: DecisionDeadline::new(DecisionPhase::UserPaused, Instant::now()),
            boost_candidate: None,
            boosting: true,
            boost: None,
            #[cfg(target_os = "windows")]
            boost_view: None,
            direct: false,
        }
    }
}

/// A profile's own download, whichever way its window names the storage
/// (`Default` or `Persistent`); only a private one (`Ephemeral`) is not.
#[cfg(any(target_os = "windows", test))]
fn profile_owned(partition: Partition) -> bool {
    !matches!(partition, Partition::Ephemeral(_))
}

/// Why a boosted download cannot wait for the next start when Zephium quits,
/// or `None` when it can: a profile's own download (a private one is never
/// kept), running or paused, that the booster runs itself (no native
/// transfer, no open destination decision), not already ending, with its
/// staging folder known, past the probe and with a journal to continue from.
/// The name is logged, so one live try shows which condition refused.
#[cfg(any(target_os = "windows", test))]
fn keep_refusal(
    profile_owned: bool,
    state: DownloadState,
    native: bool,
    ending: bool,
    staging: bool,
    probing: bool,
    journal: bool,
) -> Option<&'static str> {
    if !profile_owned {
        Some("private")
    } else if !matches!(state, DownloadState::Receiving | DownloadState::Paused) {
        Some("state")
    } else if native {
        Some("native")
    } else if ending {
        Some("ending")
    } else if !staging {
        Some("staging")
    } else if probing {
        Some("probing")
    } else if !journal {
        Some("journal")
    } else {
        None
    }
}

/// The same owner: a profile's downloads belong to the profile, whichever
/// way the calling window names its storage.
fn same_owner(a: Partition, b: Partition) -> bool {
    a.profile() == b.profile()
}

/// The one reply of a headers request. Dropped unsent, it reports none, so
/// the work the request counts is always settled.
struct HeadersAnswer {
    id: DownloadId,
    sender: mpsc::Sender<Message>,
    sent: bool,
}

impl HeadersAnswer {
    fn send(mut self, headers: Option<BoostHeaders>) {
        self.sent = true;
        let _ = self.sender.send(Message::BoostHeaders(self.id, headers));
    }
}

impl Drop for HeadersAnswer {
    fn drop(&mut self) {
        if !self.sent {
            let _ = self.sender.send(Message::BoostHeaders(self.id, None));
        }
    }
}

impl crate::host::EngineHost {
    /// Fork (T-1024): starts a direct download with the page's cookies and
    /// user agent, read from a live page view of its profile first (none when
    /// the profile has no view). They stay in memory and are never logged.
    pub(in crate::host) fn start_direct_with_page_cookies(
        &self,
        downloads: &Rc<Downloads>,
        partition: Partition,
        mut direct: DirectDownload,
    ) {
        let downloads = downloads.clone();
        let url = direct.url.clone();
        self.boost_headers_for_profile(partition.profile(), &url, move |headers| {
            if let Some(headers) = headers {
                direct.headers = headers;
            }
            downloads.start_direct(partition, direct);
        });
    }

    /// The page cookies for `url` and the user agent of any live page view of
    /// `profile`, for a download that has no page of its own any more. Never
    /// another profile's view and never a private one. `done` is called
    /// exactly once: with none when the profile has no view.
    pub(super) fn boost_headers_for_profile(
        &self,
        profile: ProfileId,
        url: &str,
        done: impl FnOnce(Option<BoostHeaders>) + 'static,
    ) {
        let view = self
            .views
            .iter()
            .find(|(id, _)| {
                self.partitions.get(*id).is_some_and(|partition| {
                    !matches!(partition, Partition::Ephemeral(_)) && partition.profile() == profile
                })
            })
            .map(|(_, view)| view);
        let Some(view) = view else {
            done(None);
            return;
        };
        #[cfg(target_os = "windows")]
        {
            use wry::WebViewExtWindows;
            platform::boost_headers(&view.view.controller(), url, done);
        }
        #[cfg(target_os = "macos")]
        {
            use wry::WebViewExtMacOS;
            platform::boost_headers(&view.view.webview(), url, done);
        }
    }
}

/// How far ahead a download may be scheduled.
const LATER_WINDOW_SECS: i64 = 7 * 24 * 60 * 60;

/// A start time is allowed from now up to seven days ahead (unix seconds).
fn later_allowed(at: i64, now: i64) -> bool {
    at >= now && at <= now.saturating_add(LATER_WINDOW_SECS)
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

/// The booster's connections and start time, on the frame's view.
fn apply_boost(view: &mut DownloadView, boost: Option<&BoostState>) {
    if let Some(boost) = boost {
        view.connections = boost.connections;
        view.scheduled_at = boost.scheduled_at.map(|at| at.to_string());
    }
}

/// Gives a profile's running jobs a new speed limit; a profile without a
/// shared limit yet gets its current preference when its first job starts.
fn follow_limit(
    limits: &mut HashMap<ProfileId, RateLimit>,
    profile: ProfileId,
    kib_per_second: Option<u32>,
) {
    if let Some(limit) = limits.get(&profile) {
        limit.set(kib_per_second);
    }
}

/// The address of the page in `view`, bounded; none when it is unreadable.
#[cfg(target_os = "windows")]
fn page_address(view: &BoostView) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::System::Com::CoTaskMemFree;
    struct Owned(PWSTR);
    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CoTaskMemFree(Some(self.0 .0.cast())) };
        }
    }
    let core = unsafe { view.CoreWebView2() }.ok()?;
    let mut value = PWSTR::null();
    unsafe { core.Source(&mut value) }.ok()?;
    let owned = Owned(value);
    if owned.0.is_null() || unsafe { owned.0.len() } > MAX_PAGE_ADDRESS {
        return None;
    }
    let text = unsafe { owned.0.to_string() }.ok()?;
    (text.len() <= MAX_PAGE_ADDRESS).then_some(text)
}

/// The address of the page in `view`, bounded; none when it is unreadable.
#[cfg(target_os = "macos")]
fn page_address(view: &objc2_web_kit::WKWebView) -> Option<String> {
    let url = unsafe { view.URL() }?;
    let value = url.absoluteString()?;
    platform::bounded(&value, MAX_PAGE_ADDRESS)
}

/// A journal is saved again once two seconds have passed.
fn journal_save_due(last: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last) >= JOURNAL_SAVE_EVERY
}

/// A probe still unanswered after six seconds is given up.
fn probe_expired(started: Instant, now: Instant) -> bool {
    now.saturating_duration_since(started) > PROBE_TIMEOUT
}

/// The state and error a paused job leaves its download in.
fn pause_state(reason: PauseReason) -> (DownloadState, Option<DownloadError>) {
    match reason {
        PauseReason::User => (DownloadState::Paused, None),
        PauseReason::ConnectionLost => (DownloadState::Paused, Some(DownloadError::ConnectionLost)),
        PauseReason::Authentication => (DownloadState::Paused, Some(DownloadError::Authentication)),
    }
}

fn pause_name(reason: PauseReason) -> &'static str {
    match reason {
        PauseReason::User => "user",
        PauseReason::ConnectionLost => "connection_lost",
        PauseReason::Authentication => "authentication",
    }
}

/// The referer the booster sends: only the page's origin
/// (`scheme://host[:port]`), never its path, query, fragment or credentials.
fn referer_origin(page: &str) -> Option<String> {
    let url = url::Url::parse(page).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

/// The request without the page's cookie, referer and user agent; none when
/// it had none of them. Only the address stays. Leaving the user agent out
/// matters (T-1152): Hetzner's speed-test hosts close the TLS connection for
/// a browser user agent (`Mozilla/5.0 ...`) that comes without a same-host
/// referer, and answer the booster's own fallback user agent normally.
fn bare_request(request: &BoostRequest) -> Option<BoostRequest> {
    if request.cookie.is_none() && request.referer.is_none() && request.user_agent.is_none() {
        return None;
    }
    let mut bare = request.clone();
    bare.cookie = None;
    bare.referer = None;
    bare.user_agent = None;
    Some(bare)
}

/// What a probe request carries, as closed words and sizes, for diagnostics.
/// Never an address, a cookie or a referer.
fn request_shape(request: &BoostRequest) -> String {
    let referer_site = request.referer.as_deref().and_then(|referer| {
        let referer = url::Url::parse(referer).ok()?;
        Some(referer.host_str() == request.url.host_str())
    });
    format!(
        "scheme={} cookie_bytes={} user_agent={} referer={}",
        request.url.scheme(),
        request.cookie.as_ref().map_or(0, String::len),
        request.user_agent.is_some(),
        match referer_site {
            Some(true) => "same_host",
            Some(false) => "other_host",
            None if request.referer.is_some() => "unreadable",
            None => "none",
        },
    )
}

/// A download error as a closed snake_case word, for diagnostics.
pub(super) fn error_name(error: DownloadError) -> String {
    let mut name = String::new();
    for (index, character) in format!("{error:?}").chars().enumerate() {
        if character.is_ascii_uppercase() {
            if index > 0 {
                name.push('_');
            }
            name.push(character.to_ascii_lowercase());
        } else {
            name.push(character);
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe_request(cookie: Option<&str>, referer: Option<&str>) -> BoostRequest {
        BoostRequest {
            url: url::Url::parse("https://files.example.test/big.iso?token=SECRETTOKEN").unwrap(),
            cookie: cookie.map(str::to_owned),
            user_agent: Some("Agent/1".into()),
            referer: referer.map(str::to_owned),
            proxy: None,
            expected_total: None,
            expected_mime: None,
        }
    }

    #[test]
    fn boost_kept_journal_is_not_written_again_unless_refused_or_changed() {
        let mut kept = JournalKept::default();
        assert!(!kept.holds("{\"a\":1}"));
        kept.json = Some("{\"a\":1}".into());
        assert!(kept.holds("{\"a\":1}"));
        assert!(!kept.holds("{\"a\":2}"));
        kept.refused.store(true, Ordering::Relaxed);
        assert!(!kept.holds("{\"a\":1}"));
    }

    #[test]
    fn boost_bare_request_drops_cookie_referer_and_user_agent_once() {
        let full = probe_request(Some("a=b"), Some("https://other.example.test"));
        let bare = bare_request(&full).expect("something to leave out");
        assert_eq!(bare.cookie, None);
        assert_eq!(bare.referer, None);
        // T-1152: the page's browser user agent goes too, so the booster's
        // own user agent is sent.
        assert_eq!(bare.user_agent, None);
        assert_eq!(bare.url, full.url);
        // The retry never repeats: nothing is left to leave out.
        assert!(bare_request(&bare).is_none());
        assert!(bare_request(&probe_request(Some("a=b"), None)).is_some());
        assert!(bare_request(&probe_request(None, Some("https://x.test"))).is_some());
        // A request that only carries the page's user agent still retries.
        let agent_only = probe_request(None, None);
        assert!(agent_only.user_agent.is_some());
        assert!(bare_request(&agent_only).is_some());
    }

    #[test]
    fn boost_request_shape_names_sizes_and_words_never_addresses() {
        let shape = request_shape(&probe_request(Some("a=b"), Some("https://other.test")));
        assert_eq!(
            shape,
            "scheme=https cookie_bytes=3 user_agent=true referer=other_host"
        );
        let same = request_shape(&probe_request(None, Some("https://files.example.test")));
        assert!(same.ends_with("referer=same_host"), "{same}");
        assert!(request_shape(&probe_request(None, None)).ends_with("referer=none"));
        assert!(request_shape(&probe_request(None, Some("not a url"))).ends_with("unreadable"));
        for text in [&shape, &same] {
            assert!(!text.contains("SECRETTOKEN") && !text.contains("example"));
        }
    }

    #[test]
    fn boost_journal_save_is_due_every_two_seconds() {
        let start = Instant::now();
        assert!(!journal_save_due(start, start));
        assert!(!journal_save_due(
            start,
            start + Duration::from_millis(1999)
        ));
        assert!(journal_save_due(start, start + Duration::from_secs(2)));
        assert!(journal_save_due(start, start + Duration::from_secs(60)));
        // A clock read before the last save never counts as due.
        assert!(!journal_save_due(start + Duration::from_secs(5), start));
    }

    #[test]
    fn boost_probe_expires_after_six_seconds() {
        let start = Instant::now();
        assert!(!probe_expired(start, start));
        assert!(!probe_expired(start, start + Duration::from_secs(6)));
        assert!(probe_expired(start, start + Duration::from_millis(6001)));
        assert!(!probe_expired(start + Duration::from_secs(10), start));
    }

    #[test]
    fn boost_pause_state_keeps_the_reason_as_its_error() {
        assert_eq!(
            pause_state(PauseReason::User),
            (DownloadState::Paused, None)
        );
        assert_eq!(
            pause_state(PauseReason::ConnectionLost),
            (DownloadState::Paused, Some(DownloadError::ConnectionLost))
        );
        assert_eq!(
            pause_state(PauseReason::Authentication),
            (DownloadState::Paused, Some(DownloadError::Authentication))
        );
        for reason in [
            PauseReason::User,
            PauseReason::ConnectionLost,
            PauseReason::Authentication,
        ] {
            assert!(pause_name(reason)
                .chars()
                .all(|c| c.is_ascii_lowercase() || c == '_'));
        }
    }

    #[test]
    fn boost_referer_is_the_page_origin_only() {
        assert_eq!(
            referer_origin("https://user:secret@files.example.test/a/b?token=SECRET#frag"),
            Some("https://files.example.test".into())
        );
        assert_eq!(
            referer_origin("http://example.test:8080/page"),
            Some("http://example.test:8080".into())
        );
        assert_eq!(
            referer_origin("https://example.test:443/page"),
            Some("https://example.test".into())
        );
        for page in [
            "about:blank",
            "data:text/html,hello",
            "file:///C:/secret.html",
            "blob:https://example.test/1234",
            "not a url",
        ] {
            assert_eq!(referer_origin(page), None, "{page}");
        }
    }

    #[test]
    fn boost_error_names_are_snake_case_words() {
        assert_eq!(error_name(DownloadError::ConnectionLost), "connection_lost");
        assert_eq!(error_name(DownloadError::DiskFull), "disk_full");
        assert_eq!(error_name(DownloadError::Integrity), "integrity");
        assert_eq!(error_name(DownloadError::FileTooLarge), "file_too_large");
    }

    #[test]
    fn boost_current_journal_carries_the_pause_and_schedule() {
        let total = 8 * 1024 * 1024;
        let journal = Journal {
            v: JOURNAL_VERSION,
            url: "https://example.test/big.iso".into(),
            validator: zephium_download_booster::journal::Validator {
                etag: Some("\"v1\"".into()),
                last_modified: None,
            },
            total,
            parts: plan_parts(total, MAX_PARTS),
            user_paused: false,
            scheduled_at: None,
        };
        let mut state = BoostState {
            request: BoostRequest {
                url: url::Url::parse("https://example.test/big.iso").unwrap(),
                cookie: None,
                user_agent: None,
                referer: None,
                proxy: None,
                expected_total: Some(total),
                expected_mime: None,
            },
            journal: None,
            connections: 0,
            journal_saved: Instant::now(),
            journal_kept: JournalKept::default(),
            probe_started: Some(Instant::now()),
            user_paused: true,
            scheduled_at: Some(1_700_000_000),
            wait: None,
        };
        assert!(state.current_journal().is_none());
        state.journal = Some(journal);
        let current = state.current_journal().unwrap();
        assert!(current.user_paused);
        assert_eq!(current.scheduled_at, Some(1_700_000_000));
        assert!(current.to_json().is_some());
    }

    #[test]
    fn boost_later_allows_now_up_to_seven_days() {
        let now = 1_800_000_000;
        let day = 24 * 60 * 60;
        assert!(!later_allowed(now - 1, now));
        assert!(!later_allowed(0, now));
        assert!(later_allowed(now, now));
        assert!(later_allowed(now + day, now));
        assert!(later_allowed(now + 7 * day, now));
        assert!(!later_allowed(now + 7 * day + 1, now));
        assert!(!later_allowed(now + 8 * day, now));
        assert!(!later_allowed(i64::MAX, now));
        assert!(later_allowed(i64::MAX, i64::MAX));
    }

    fn sample_state(connections: u8, scheduled_at: Option<i64>) -> BoostState {
        BoostState {
            request: BoostRequest {
                url: url::Url::parse("https://example.test/big.iso").unwrap(),
                cookie: None,
                user_agent: None,
                referer: None,
                proxy: None,
                expected_total: None,
                expected_mime: None,
            },
            journal: None,
            connections,
            journal_saved: Instant::now(),
            journal_kept: JournalKept::default(),
            probe_started: None,
            user_paused: false,
            scheduled_at,
            wait: None,
        }
    }

    fn sample_record() -> DownloadRecord {
        DownloadRecord {
            id: DownloadId::generate(),
            session: DownloadId::generate(),
            revision: 1,
            created_at: 1,
            filename: "big.iso".into(),
            source: "https://example.test".into(),
            source_is_context: false,
            state: DownloadState::Receiving,
            received: 0,
            total: Some(10),
            error: None,
            destination: None,
            staging: None,
            staging_identity: None,
            identity: None,
            writer: None,
            writer_released: false,
            insecure: false,
        }
    }

    #[test]
    fn boost_view_shows_connections_and_start_time() {
        let record = sample_record();
        let mut view = record.view();
        apply_boost(&mut view, None);
        assert_eq!((view.connections, view.scheduled_at.clone()), (0, None));
        apply_boost(&mut view, Some(&sample_state(6, Some(1_800_000_000))));
        assert_eq!(view.connections, 6);
        assert_eq!(view.scheduled_at.as_deref(), Some("1800000000"));
        let mut view = record.view();
        apply_boost(&mut view, Some(&sample_state(0, None)));
        assert_eq!((view.connections, view.scheduled_at), (0, None));
    }

    #[test]
    fn boost_speed_limit_change_reaches_running_jobs_at_once() {
        let profile = ProfileId::generate();
        let other = ProfileId::generate();
        let now = Instant::now();
        let mut limits = HashMap::new();
        let job = RateLimit::new(Some(512));
        let other_job = RateLimit::new(Some(512));
        limits.insert(profile, job.clone());
        limits.insert(other, other_job.clone());
        let ten_mib = 10 * 1024 * 1024;
        assert!(job.take(ten_mib, now) > Duration::ZERO);
        follow_limit(&mut limits, profile, None);
        // The job that already runs is no longer limited; another profile's is.
        assert_eq!(job.take(ten_mib, now), Duration::ZERO);
        assert!(other_job.take(ten_mib, now) > Duration::ZERO);
        follow_limit(&mut limits, profile, Some(512));
        assert!(job.take(ten_mib, now) > Duration::ZERO);
        // A profile without a shared limit is left alone.
        follow_limit(&mut limits, ProfileId::generate(), None);
        assert_eq!(limits.len(), 2);
    }

    #[test]
    fn boost_is_kept_for_restart_only_when_it_can_continue() {
        let state = DownloadState::Receiving;
        assert_eq!(
            keep_refusal(true, state, false, false, true, false, true),
            None
        );
        assert_eq!(
            keep_refusal(true, DownloadState::Paused, false, false, true, false, true),
            None
        );
        // A private download, a native or undecided one, one already ending,
        // one without its staging folder, one still probing, one without a
        // journal, and one in any other state are cancelled as before, and
        // each says which condition refused.
        assert_eq!(
            keep_refusal(false, state, false, false, true, false, true),
            Some("private")
        );
        assert_eq!(
            keep_refusal(true, state, true, false, true, false, true),
            Some("native")
        );
        assert_eq!(
            keep_refusal(true, state, false, true, true, false, true),
            Some("ending")
        );
        assert_eq!(
            keep_refusal(true, state, false, false, false, false, true),
            Some("staging")
        );
        assert_eq!(
            keep_refusal(true, state, false, false, true, true, true),
            Some("probing")
        );
        assert_eq!(
            keep_refusal(true, state, false, false, true, false, false),
            Some("journal")
        );
        for other in [
            DownloadState::Pending,
            DownloadState::Held,
            DownloadState::Cancelling,
            DownloadState::Finalizing,
            DownloadState::Interrupted,
        ] {
            assert_eq!(
                keep_refusal(true, other, false, false, true, false, true),
                Some("state")
            );
        }
    }

    /// T-1144: a live Windows download of a normal window is `Default`, not
    /// `Persistent`; only a private one is refused. A paused boosted download
    /// as the live path leaves it (booster-run, no native transfer, no held
    /// reply, destination open, probe answered, journal kept) is kept.
    #[test]
    fn a_live_boosted_download_of_the_default_storage_is_kept_for_restart() {
        let profile = ProfileId::generate();
        assert!(profile_owned(Partition::Default(profile)));
        assert!(profile_owned(Partition::Persistent(profile)));
        assert!(!profile_owned(Partition::Ephemeral(profile)));
        for partition in [Partition::Default(profile), Partition::Persistent(profile)] {
            for state in [DownloadState::Receiving, DownloadState::Paused] {
                assert_eq!(
                    keep_refusal(
                        profile_owned(partition),
                        state,
                        false,
                        false,
                        true,
                        false,
                        true
                    ),
                    None
                );
            }
        }
        assert_eq!(
            keep_refusal(
                profile_owned(Partition::Ephemeral(profile)),
                DownloadState::Paused,
                false,
                false,
                true,
                false,
                true
            ),
            Some("private")
        );
    }

    fn sample_journal(user_paused: bool, scheduled_at: Option<i64>) -> Journal {
        let total = 8 * 1024 * 1024;
        Journal {
            v: JOURNAL_VERSION,
            url: "https://example.test/big.iso".into(),
            validator: zephium_download_booster::journal::Validator {
                etag: None,
                last_modified: None,
            },
            total,
            parts: plan_parts(total, MAX_PARTS),
            user_paused,
            scheduled_at,
        }
    }

    #[test]
    fn boost_restore_action_follows_the_pause_and_the_schedule() {
        let now = 1_800_000_000;
        // Nothing the person asked for: it simply continues.
        assert_eq!(
            restore_action(&sample_journal(false, None), now),
            RestoreAction::Resume
        );
        // A pause the person asked for stays.
        assert_eq!(
            restore_action(&sample_journal(true, None), now),
            RestoreAction::StayPaused
        );
        // A start time still ahead is kept (such a download is user-paused).
        assert_eq!(
            restore_action(&sample_journal(true, Some(now + 60)), now),
            RestoreAction::Scheduled(now + 60)
        );
        assert_eq!(
            restore_action(&sample_journal(false, Some(now + 1)), now),
            RestoreAction::Scheduled(now + 1)
        );
        // A start time that has come continues the download.
        assert_eq!(
            restore_action(&sample_journal(true, Some(now)), now),
            RestoreAction::Resume
        );
        assert_eq!(
            restore_action(&sample_journal(true, Some(now - 3600)), now),
            RestoreAction::Resume
        );
        assert_eq!(
            restore_action(&sample_journal(false, Some(0)), now),
            RestoreAction::Resume
        );
    }

    #[test]
    fn boost_header_source_prefers_a_page_view_then_memory_then_waits_or_goes_without() {
        // A page view of the profile always wins, whatever is in memory.
        for memory in [false, true] {
            for automatic in [false, true] {
                assert_eq!(header_choice(true, memory, automatic), HeaderChoice::Fresh);
            }
        }
        // No page view: the cookies held since the takeover.
        assert_eq!(header_choice(false, true, false), HeaderChoice::Memory);
        assert_eq!(header_choice(false, true, true), HeaderChoice::Memory);
        // No view and none in memory: the person's own Resume starts without
        // cookies; a start nobody watches waits for a view.
        assert_eq!(header_choice(false, false, false), HeaderChoice::NoCookies);
        assert_eq!(header_choice(false, false, true), HeaderChoice::Wait);
        assert!(!StartKind::User.automatic());
        assert!(StartKind::Scheduled.automatic());
        assert!(StartKind::Restart.automatic());
    }

    #[test]
    fn boost_resume_pressed_during_a_restart_wait_stops_waiting_for_a_page() {
        let start = Instant::now();
        let mut wait = HeaderWait::new(StartKind::Restart, start);
        assert!(wait.automatic());
        // First press with nothing in flight: ask now, and go without cookies.
        assert!(wait.press());
        assert!(!wait.automatic());
        // A second press does not ask again.
        assert!(!wait.press());
        // A request in flight answers for itself.
        let mut busy = HeaderWait::new(StartKind::Restart, start);
        busy.in_flight = true;
        assert!(!busy.press());
        assert!(!busy.automatic());
        // The person's own start was never automatic.
        assert!(!HeaderWait::new(StartKind::User, start).automatic());
    }

    #[test]
    fn boost_headers_wait_retries_every_five_seconds_and_gives_up_after_two_minutes() {
        let start = Instant::now();
        let mut wait = HeaderWait::new(StartKind::Restart, start);
        // The first attempt is due at once.
        assert_eq!(headers_step(&wait, start), HeadersStep::Retry);
        wait.in_flight = true;
        wait.last_try = start;
        // Nothing happens while an answer is awaited.
        assert_eq!(
            headers_step(&wait, start + Duration::from_secs(300)),
            HeadersStep::Idle
        );
        wait.in_flight = false;
        assert_eq!(headers_step(&wait, start), HeadersStep::Idle);
        assert_eq!(
            headers_step(&wait, start + Duration::from_millis(4999)),
            HeadersStep::Idle
        );
        assert_eq!(
            headers_step(&wait, start + Duration::from_secs(5)),
            HeadersStep::Retry
        );
        wait.last_try = start + Duration::from_secs(115);
        assert_eq!(
            headers_step(&wait, start + Duration::from_secs(119)),
            HeadersStep::Idle
        );
        assert_eq!(
            headers_step(&wait, start + Duration::from_secs(120)),
            HeadersStep::GiveUp
        );
    }

    #[test]
    fn boost_unsent_headers_answer_reports_none_once() {
        let (sender, receiver) = mpsc::channel();
        let id = DownloadId::generate();
        drop(HeadersAnswer {
            id,
            sender: sender.clone(),
            sent: false,
        });
        assert!(matches!(
            receiver.try_recv(),
            Ok(Message::BoostHeaders(got, None)) if got == id
        ));
        HeadersAnswer {
            id,
            sender,
            sent: false,
        }
        .send(Some(BoostHeaders {
            cookie: Some("a=b".into()),
            user_agent: None,
        }));
        assert!(matches!(
            receiver.try_recv(),
            Ok(Message::BoostHeaders(_, Some(_)))
        ));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn boost_owner_is_the_profile_not_the_storage_name() {
        let profile = ProfileId::generate();
        assert!(same_owner(
            Partition::Persistent(profile),
            Partition::Default(profile)
        ));
        assert!(!same_owner(
            Partition::Persistent(profile),
            Partition::Persistent(ProfileId::generate())
        ));
    }

    #[test]
    fn boost_handed_over_reply_never_reaches_the_failure_closure() {
        let failures = Rc::new(Cell::new(0));
        let handed = Rc::new(Cell::new(0));
        let (failed, boosted) = (failures.clone(), handed.clone());
        DestinationReply::with_boost(
            move |path| {
                if path.is_none() {
                    failed.set(failed.get() + 1);
                }
            },
            move || boosted.set(boosted.get() + 1),
        )
        .finish_boosted();
        assert_eq!((failures.get(), handed.get()), (0, 1));
    }

    #[test]
    fn direct_fallback_covers_every_decline_reason() {
        let all = [
            DeclineReason::Small,
            DeclineReason::NoRanges,
            DeclineReason::NoValidator,
            DeclineReason::Mismatch,
            DeclineReason::Refused,
            DeclineReason::Timeout,
            DeclineReason::Network,
            DeclineReason::Private,
            DeclineReason::Off,
            DeclineReason::Busy,
            DeclineReason::Proxy,
            DeclineReason::Scheme,
        ];
        for reason in all {
            match direct_fallback(reason) {
                DirectPlan::Single => assert!(
                    matches!(
                        reason,
                        DeclineReason::NoRanges | DeclineReason::NoValidator | DeclineReason::Small
                    ),
                    "{reason:?} must not run in one stream"
                ),
                DirectPlan::Refuse(error) => {
                    assert!(
                        matches!(error, DownloadError::Server | DownloadError::Network),
                        "{reason:?} ends with {error:?}"
                    );
                }
            }
        }
        assert_eq!(direct_fallback(DeclineReason::NoRanges), DirectPlan::Single);
        assert_eq!(
            direct_fallback(DeclineReason::Refused),
            DirectPlan::Refuse(DownloadError::Server)
        );
        assert_eq!(
            direct_fallback(DeclineReason::Timeout),
            DirectPlan::Refuse(DownloadError::Network)
        );
    }

    #[test]
    fn direct_debug_hides_url_and_cookie() {
        let direct = DirectDownload {
            url: "https://videos.example.test/clip.mp4?token=SECRETTOKEN".into(),
            filename: "clip.mp4".into(),
            headers: BoostHeaders {
                cookie: Some("sid=SECRETCOOKIE".into()),
                user_agent: Some("SecretAgent/1".into()),
            },
            referer: Some("https://videos.example.test".into()),
            source: (),
        };
        for text in [format!("{direct:?}"), format!("{direct:#?}")] {
            for secret in ["SECRETTOKEN", "SECRETCOOKIE", "SecretAgent", "example.test"] {
                assert!(!text.contains(secret), "{text} shows {secret}");
            }
        }
    }

    #[test]
    fn direct_refusal_names_the_first_reason() {
        assert_eq!(direct_refusal(false, false, false, 0, 0, true), None);
        assert_eq!(
            direct_refusal(true, true, true, 99, 99, false),
            Some("stopping")
        );
        assert_eq!(
            direct_refusal(false, true, true, 99, 99, false),
            Some("retired")
        );
        assert_eq!(
            direct_refusal(false, false, true, 99, 99, false),
            Some("private")
        );
        assert_eq!(
            direct_refusal(false, false, false, MAX_ACTIVE_DOWNLOADS, 0, false),
            Some("capacity")
        );
        assert_eq!(
            direct_refusal(false, false, false, 0, MAX_BACKGROUND_WORK, true),
            Some("capacity")
        );
        assert_eq!(
            direct_refusal(false, false, false, MAX_ACTIVE_DOWNLOADS - 1, 0, false),
            Some("unavailable")
        );
    }

    #[test]
    fn direct_progress_without_a_stated_length_has_no_total() {
        assert_eq!(progress_total(0), None);
        assert_eq!(progress_total(1), Some(1));
        assert_eq!(progress_total(u64::MAX), Some(u64::MAX));
    }
}
