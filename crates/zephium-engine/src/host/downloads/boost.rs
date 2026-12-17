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
    /// Some while the probe runs.
    pub(super) probe_started: Option<Instant>,
    pub(super) user_paused: bool,
    pub(super) scheduled_at: Option<i64>,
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
                probe_started: Some(now),
                user_paused: false,
                scheduled_at: None,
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
        // The booster answers exactly once, also when it stops first.
        self.work.set(self.work.get() + 1);
        let sender = self.sender.clone();
        if let Some(booster) = self.booster.borrow().as_ref() {
            booster.probe(request, move |verdict| {
                let _ = sender.send(Message::BoostProbed(id, verdict));
            });
        }
    }

    pub(super) fn boost_probed(self: &Rc<Self>, id: DownloadId, verdict: ProbeVerdict) {
        if !self.probing(id) {
            return;
        }
        let (total, validator) = match verdict {
            ProbeVerdict::Boost { total, validator } => (total, validator),
            ProbeVerdict::Decline(reason) => {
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
                    && transfer
                        .boost
                        .as_ref()
                        .and_then(|boost| boost.scheduled_at)
                        .is_some_and(|at| at <= now)
            })
            .map(|(id, transfer)| (*id, transfer.partition))
            .collect();
        for (id, partition) in due {
            match self.start_boost_job(partition, id) {
                Ok(()) => {
                    crate::diagnostics::note(format_args!("downloads: boost started as scheduled"))
                }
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

    /// The booster runs (or probes) this download of `partition`.
    pub(super) fn is_boosted(&self, partition: Partition, id: DownloadId) -> bool {
        self.active
            .borrow()
            .get(&id)
            .is_some_and(|transfer| transfer.partition == partition && transfer.boost.is_some())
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
                transfer.partition == partition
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
        self.start_boost_job(partition, id)?;
        crate::diagnostics::note(format_args!("downloads: boost resumed"));
        Ok(())
    }

    /// Starts a new job for a paused boosted download from its journal. The
    /// cookies of the takeover are used again: the page's view is not kept
    /// after the hand-over. A server that no longer accepts them pauses the
    /// job again with an authentication error.
    fn start_boost_job(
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
        // Checked first: nothing changes when the booster cannot start.
        let ready = self.active.borrow().get(&id).is_some_and(|transfer| {
            transfer.partition == partition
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
        if !ready {
            return Err(DownloadError::Invalid);
        }
        if !self.ensure_booster() {
            return Err(DownloadError::Unavailable);
        }
        let (request, payload, journal, json) = {
            let mut active = self.active.borrow_mut();
            let transfer = active.get_mut(&id).ok_or(DownloadError::Invalid)?;
            let payload = transfer
                .destination
                .as_ref()
                .map(Destination::payload)
                .ok_or(DownloadError::Invalid)?;
            let boost = transfer.boost.as_mut().ok_or(DownloadError::Invalid)?;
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
            (request, payload, journal, json)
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
                    transfer.partition == partition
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
                    let mut moved = transfer.record.update_progress(received, Some(total));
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

    fn save_boost(&self, partition: Partition, id: DownloadId, journal: String) {
        if matches!(partition, Partition::Ephemeral(_)) {
            return;
        }
        let sent = self.store.download_call(
            partition.profile(),
            DownloadStoreCall::SaveBoost { id, journal },
            Box::new(|reply| {
                if !matches!(reply, DownloadStoreReply::Saved) {
                    crate::diagnostics::note(format_args!("downloads: boost journal not saved"));
                }
            }),
        );
        if !sent {
            crate::diagnostics::note(format_args!("downloads: boost journal not saved"));
        }
    }

    fn clear_boost(&self, partition: Partition, id: DownloadId) {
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

impl Transfer {
    /// The download as the frame sees it.
    pub(super) fn view(&self) -> DownloadView {
        let mut view = self.record.view();
        apply_boost(&mut view, self.boost.as_ref());
        view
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

/// A download error as a closed snake_case word, for diagnostics.
fn error_name(error: DownloadError) -> String {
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
            probe_started: Some(Instant::now()),
            user_paused: true,
            scheduled_at: Some(1_700_000_000),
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
            probe_started: None,
            user_paused: false,
            scheduled_at,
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
}
