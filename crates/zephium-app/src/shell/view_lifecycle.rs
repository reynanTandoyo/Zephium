//! Bounded native-view residency, discard, crash, and process recovery.

use super::*;
use zephium_core::ports::engine::MemoryPressure;

// The few most recently used hidden pages stay warm for instant switching;
// older hidden pages sleep after the chosen idle grace, whatever the tab
// count. Above the pressure watermark, under critical OS pressure, or while a
// foreground page waits for a slot, the least recently used page goes first
// without waiting. The absolute ceiling mirrors the engine's native tab
// budget; it is a backstop for kept-awake and protected pages, while OS
// memory pressure is the real budget. Pages are never force-discarded: the
// engine probe still vetoes anything a reload would lose.
pub(super) const WARM_VIEW_LIMIT: usize = 2;
pub(super) const LIVE_VIEW_PRESSURE_LIMIT: usize = 24;
pub(super) const LIVE_VIEW_ABSOLUTE_LIMIT: usize = 64;
const _: () = assert!(LIVE_VIEW_ABSOLUTE_LIMIT >= LIVE_VIEW_PRESSURE_LIMIT + MAX_VISIBLE_PANES);
pub(super) const MAX_CONCURRENT_DISCARD_PROBES: usize = 4;
pub(super) const DISCARD_IDLE_GRACE: std::time::Duration = std::time::Duration::from_secs(30 * 60);
// Throttle hidden pages for five minutes before requesting suspension.
const DORMANT_GRACE: std::time::Duration = std::time::Duration::from_secs(5 * 60);
// A system memory warning can last for hours on small machines; a short
// grace keeps tabs the user is actively switching between from reloading.
const WARNING_IDLE_GRACE: std::time::Duration = std::time::Duration::from_secs(2 * 60);
// A few pages hold most of a session's memory. One whose renderer exceeds the
// heavy threshold sleeps after a short grace, even inside the warm set; only
// the most recent hidden page stays for instant back-and-forth.
const HEAVY_PAGE: (u64, std::time::Duration) = (256 << 20, std::time::Duration::from_secs(3 * 60));
const MEMORY_SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);
// The warm spare saves about 150 ms on the next page a person opens, at the
// cost of a renderer process. Once browsing has been quiet this long it is let
// go; the next completed load warms another.
pub(super) const SPARE_IDLE: std::time::Duration = std::time::Duration::from_secs(3 * 60);
pub(super) const DISCARD_PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
pub(super) const DISCARD_PROTECTED_RETRY: std::time::Duration =
    std::time::Duration::from_secs(5 * 60);
const CAPACITY_WAIT: std::time::Duration = std::time::Duration::from_secs(4);

pub(super) struct CapacityRequest {
    id: ItemId,
    profile: ProfileId,
    window: WindowId,
    space: SpaceId,
    url: String,
    pub(super) deadline: std::time::Instant,
}

#[derive(Clone)]
pub(super) enum PendingDiscardProbe {
    Probing {
        probe: DiscardProbeId,
        committed_url: String,
        deadline: std::time::Instant,
    },
    Closing {
        probe: DiscardProbeId,
        recreate: bool,
        deferred_navigation: Option<String>,
        reload_on_refusal: bool,
    },
}

const NOTIFICATION_REFRESH: std::time::Duration = std::time::Duration::from_secs(60);
type NotificationOrigins = std::collections::HashSet<zephium_core::permissions::PageOrigin>;
type NotificationReplies = std::sync::Arc<
    std::sync::Mutex<std::collections::HashMap<ProfileId, (u64, Option<NotificationOrigins>)>>,
>;

// Fork (T-772): a native read unanswered this long is lost and may be asked
// again; at most this many lost reads per profile await a late answer.
const NOTIFICATION_PENDING_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const MAX_LOST_NOTIFICATION_READS: u8 = 4;

struct NotificationObservation {
    request: u64,
    private: bool,
    pending: bool,
    valid: bool,
    checked: Option<std::time::Instant>,
    allowed: Option<NotificationOrigins>,
    /// Fork (T-772): when the pending read was asked, and how many reads
    /// were given up as lost since the last answer.
    asked: std::time::Instant,
    lost: u8,
}

/// Fork (T-772): a profile's sleep gate as last logged.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NotificationGate {
    Read(usize),
    Unreadable,
    Lost,
}

#[derive(Default)]
struct NotificationSleepState {
    native: bool,
    next: u64,
    profiles: std::collections::HashMap<ProfileId, NotificationObservation>,
    replies: NotificationReplies,
    /// Fork (T-772): the gate last logged per profile.
    logged: std::collections::HashMap<ProfileId, NotificationGate>,
}
impl NotificationSleepState {
    /// Fork (T-772): whether `profile`'s pending read is lost, so `begin`
    /// replaces it.
    fn read_lost(&self, profile: ProfileId, now: std::time::Instant) -> bool {
        self.profiles.get(&profile).is_some_and(|observation| {
            observation.pending
                && observation.lost < MAX_LOST_NOTIFICATION_READS
                && now.saturating_duration_since(observation.asked) >= NOTIFICATION_PENDING_TIMEOUT
        })
    }

    /// Fork (T-772): the gate an answered, current read gives `profile`;
    /// none while a read is still out.
    fn gate(&self, profile: ProfileId) -> Option<NotificationGate> {
        self.profiles
            .get(&profile)
            .filter(|observation| {
                !observation.pending && observation.valid && observation.checked.is_some()
            })
            .map(|observation| match &observation.allowed {
                Some(allowed) => NotificationGate::Read(allowed.len()),
                None => NotificationGate::Unreadable,
            })
    }

    /// Fork (T-772): logs `gate` once per change for `profile`.
    fn note(&mut self, profile: ProfileId, gate: NotificationGate) {
        if self.logged.insert(profile, gate) == Some(gate) {
            return;
        }
        match gate {
            NotificationGate::Read(allowed) => {
                crate::diagnostic!("sleep: notification permissions read ({allowed} allowed)")
            }
            NotificationGate::Unreadable => {
                crate::diagnostic!("sleep: notification permissions unreadable; pages stay awake")
            }
            NotificationGate::Lost => crate::diagnostic!(
                "sleep: notification permissions read pending too long; asking again"
            ),
        }
    }

    fn invalidate(&mut self, profile: ProfileId) {
        if let Some(observation) = self.profiles.get_mut(&profile) {
            observation.valid = false;
            if !observation.private {
                observation.allowed = None;
            }
            observation.checked = None;
        }
    }
    fn invalidate_all(&mut self) {
        for observation in self.profiles.values_mut() {
            observation.valid = false;
            if !observation.private {
                observation.allowed = None;
            }
            observation.checked = None;
        }
    }
    fn reconcile(&mut self, live: &std::collections::HashSet<ProfileId>, now: std::time::Instant) {
        let replies = std::mem::take(
            &mut *self
                .replies
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for (profile, (request, allowed)) in replies {
            if let Some(observation) = self
                .profiles
                .get_mut(&profile)
                .filter(|observation| observation.request == request && observation.pending)
            {
                observation.pending = false;
                observation.lost = 0;
                if observation.valid && live.contains(&profile) {
                    observation.allowed = allowed.or_else(|| {
                        observation
                            .private
                            .then(|| observation.allowed.take().unwrap_or_default())
                    });
                    observation.checked = Some(now);
                }
            }
        }
        // Unresolved native reads still own reservations, even after profile
        // retirement. They cannot be replaced around an unknown callback.
        self.profiles
            .retain(|profile, observation| live.contains(profile) || observation.pending);
        let profiles = &self.profiles;
        self.logged
            .retain(|profile, _| profiles.contains_key(profile));
    }
    fn begin(&mut self, profile: ProfileId, private: bool, now: std::time::Instant) -> Option<u64> {
        if !self.native {
            return None;
        }
        // Fork (T-772): a read that never answers would otherwise keep every
        // page of the profile awake for the whole session. Replacing it is
        // safe: its late reply carries an older request number, which
        // `reconcile` ignores and the reply buffer never lets overwrite a
        // newer one; the profile keeps its one slot here and in the reply
        // buffer, so the profile bound is unchanged; and at most
        // MAX_LOST_NOTIFICATION_READS lost callbacks per profile stay
        // outstanding before it waits again as before.
        let lost = self.read_lost(profile, now);
        if let Some(observation) = self.profiles.get(&profile) {
            if (observation.pending && !lost)
                || observation.checked.is_some_and(|checked| {
                    now.saturating_duration_since(checked) < NOTIFICATION_REFRESH
                })
            {
                return None;
            }
        } else if self.profiles.len() >= zephium_core::session::MAX_SESSION_PROFILES {
            return None;
        }
        let Some(request) = self.next.checked_add(1) else {
            self.invalidate(profile);
            return None;
        };
        self.next = request;
        let prior = self.profiles.remove(&profile);
        let lost_reads = prior.as_ref().map_or(0, |observation| {
            observation.lost + u8::from(observation.pending)
        });
        let (checked, allowed) = prior
            .filter(|observation| observation.valid || observation.private)
            .map_or((None, None), |observation| {
                (observation.checked, observation.allowed)
            });
        self.profiles.insert(
            profile,
            NotificationObservation {
                request,
                private,
                pending: true,
                valid: true,
                checked,
                allowed,
                asked: now,
                lost: lost_reads,
            },
        );
        Some(request)
    }
    fn keeps_awake(
        &self,
        profile: ProfileId,
        origin: Option<&zephium_core::permissions::PageOrigin>,
        established: bool,
    ) -> bool {
        self.native
            && self.profiles.get(&profile).is_none_or(|observation| {
                (observation.pending && !established)
                    || !observation.valid
                    || observation
                        .allowed
                        .as_ref()
                        .is_none_or(|allowed| origin.is_none_or(|origin| allowed.contains(origin)))
            })
    }
    /// Fork (T-785): whether a valid answered read keeps `origin` awake: it
    /// lists the origin, or the page has none. A read never answered, one
    /// invalidated since, or an unreadable one says nothing yet.
    fn grants(
        &self,
        profile: ProfileId,
        origin: Option<&zephium_core::permissions::PageOrigin>,
    ) -> bool {
        self.native
            && self.profiles.get(&profile).is_some_and(|observation| {
                observation.valid
                    && observation
                        .allowed
                        .as_ref()
                        .is_some_and(|allowed| origin.is_none_or(|origin| allowed.contains(origin)))
            })
    }
}

pub(super) struct ResidencyState {
    pub(super) sleeping: bool,
    notifications: NotificationSleepState,
    exceptions: Vec<String>,
    /// Fork: hosts of the Essentials kept running (`essentials.keep_alive`),
    /// at most `MAX_KEEP_ALIVE_ESSENTIALS`, never in a private profile.
    pub(super) keep_alive: Vec<String>,
    /// Fork: the launch preload of kept-running Essentials has been decided,
    /// so a chrome reload or an Essential the person closed never reloads it.
    pub(super) keep_alive_preloaded: bool,
    memory_pressure: MemoryPressure,
    preferred_limits: (usize, usize),
    pub(super) heavy_page: (u64, std::time::Duration),
    pub(super) page_bytes: std::collections::HashMap<ItemId, u64>,
    memory_sampled: Option<std::time::Instant>,
    pub(super) capacity_requests: std::collections::VecDeque<CapacityRequest>,
    capacity_blocked: std::collections::HashMap<ItemId, String>,
    pub(super) recent: Vec<ItemId>,
    pub(super) last_focus: std::collections::HashMap<ItemId, std::time::Instant>,
    pub(super) resident_since: std::collections::HashMap<ItemId, std::time::Instant>,
    pub(super) inactive_since: std::collections::HashMap<ItemId, std::time::Instant>,
    last_protected: std::collections::HashSet<ItemId>,
    last_shown: std::collections::HashSet<ItemId>,
    pub(super) dormant_min: std::time::Duration,
    pub(super) dormant_sent: Vec<ItemId>,
    /// The number of the last desired set sent, and the one each page in it
    /// was first asked under: a refusal answering an older ask is stale.
    pub(super) dormant_request: u64,
    pub(super) dormant_asked: std::collections::HashMap<ItemId, u64>,
    /// Hidden pages the engine could not suspend; they run until shown again
    /// and stay out of the desired dormant set, so it matches the engine.
    pub(super) suspend_refused: std::collections::HashSet<ItemId>,
    pub(super) discard_idle_min: std::time::Duration,
    pub(super) discard_probe_timeout: std::time::Duration,
    pub(super) discard_protected_retry: std::time::Duration,
    pub(super) warm_view_limit: usize,
    pub(super) live_view_pressure_limit: usize,
    pub(super) next_discard_probe: u64,
    pub(super) discard_probes: std::collections::HashMap<ItemId, PendingDiscardProbe>,
    pub(super) discard_protected_until: std::collections::HashMap<ItemId, std::time::Instant>,
    /// While a warm spare may be waiting, the last browsing activity.
    pub(super) spare_activity: Option<std::time::Instant>,
    /// Fork (DEC-080, T-772): a hidden page frozen past the sleep time is
    /// asleep like Edge's sleeping tabs, keeping its history and scroll.
    /// Windows freezes (WebView2 suspend) the pages its engine will not
    /// unload; macOS shows only unloaded pages asleep, as before.
    pub(super) freeze_shows_asleep: bool,
    /// The pages shown frozen in the last projection of each.
    pub(super) frozen: std::collections::HashSet<ItemId>,
    /// Fork (T-983): tabs the person put to sleep from the tab menu; they count as idle and outside the warm set until shown, closed or refused.
    pub(super) sleep_now: std::collections::HashSet<ItemId>,
}

impl Default for ResidencyState {
    fn default() -> Self {
        Self {
            sleeping: true,
            // macOS never admits Notifications and has no native grant catalog.
            // Windows must observe WebView2's durable native decisions.
            notifications: NotificationSleepState {
                native: cfg!(target_os = "windows"),
                ..Default::default()
            },
            exceptions: Vec::new(),
            keep_alive: Vec::new(),
            keep_alive_preloaded: false,
            memory_pressure: MemoryPressure::Normal,
            preferred_limits: (WARM_VIEW_LIMIT, LIVE_VIEW_PRESSURE_LIMIT),
            heavy_page: HEAVY_PAGE,
            page_bytes: std::collections::HashMap::new(),
            memory_sampled: None,
            capacity_requests: std::collections::VecDeque::new(),
            capacity_blocked: std::collections::HashMap::new(),
            recent: Vec::new(),
            last_focus: std::collections::HashMap::new(),
            resident_since: std::collections::HashMap::new(),
            inactive_since: std::collections::HashMap::new(),
            last_protected: std::collections::HashSet::new(),
            last_shown: std::collections::HashSet::new(),
            dormant_min: DORMANT_GRACE,
            dormant_sent: Vec::new(),
            dormant_request: 0,
            dormant_asked: std::collections::HashMap::new(),
            suspend_refused: std::collections::HashSet::new(),
            discard_idle_min: DISCARD_IDLE_GRACE,
            discard_probe_timeout: DISCARD_PROBE_TIMEOUT,
            discard_protected_retry: DISCARD_PROTECTED_RETRY,
            warm_view_limit: WARM_VIEW_LIMIT,
            live_view_pressure_limit: LIVE_VIEW_PRESSURE_LIMIT,
            next_discard_probe: 0,
            discard_probes: std::collections::HashMap::new(),
            discard_protected_until: std::collections::HashMap::new(),
            spare_activity: None,
            freeze_shows_asleep: cfg!(target_os = "windows"),
            frozen: std::collections::HashSet::new(),
            sleep_now: std::collections::HashSet::new(),
        }
    }
}

impl ResidencyState {
    pub(super) fn load(store: &dyn zephium_core::ports::store::Store) -> Self {
        let mut state = Self::default();
        for key in [
            "performance.sleep",
            "performance.after",
            "performance.memory",
            "performance.exceptions",
            "essentials.keep_alive",
        ] {
            if let Some(value) = store.app_setting(key) {
                state.apply_setting(key, &value);
            }
        }
        state
    }

    fn apply_setting(&mut self, key: &str, value: &str) {
        if !zephium_core::preferences::value_allowed(key, value) {
            return;
        }
        match key {
            "performance.sleep" => self.sleeping = value == "true",
            "performance.after" => {
                let minutes = value.parse::<u64>().unwrap_or(30);
                self.discard_idle_min = std::time::Duration::from_secs(minutes * 60);
                self.dormant_min = DORMANT_GRACE;
            }
            "performance.memory" => {
                self.preferred_limits = match value {
                    "save-memory" => (2, 12),
                    "keep-ready" => (10, 28),
                    _ => (WARM_VIEW_LIMIT, LIVE_VIEW_PRESSURE_LIMIT),
                };
                self.heavy_page = match value {
                    "save-memory" => (160 << 20, std::time::Duration::from_secs(60)),
                    "keep-ready" => (512 << 20, std::time::Duration::from_secs(10 * 60)),
                    _ => HEAVY_PAGE,
                };
                self.update_limits();
            }
            "performance.exceptions" => {
                self.exceptions = value.lines().map(str::to_owned).collect()
            }
            "essentials.keep_alive" => {
                self.keep_alive = zephium_core::preferences::keep_alive_sites(value)
            }
            _ => {}
        }
    }

    /// Fork: a quiet preload is only worth a renderer while memory is fine.
    pub(super) fn memory_is_normal(&self) -> bool {
        self.memory_pressure == MemoryPressure::Normal
    }

    fn update_limits(&mut self) {
        let (warm, pressure) = self.preferred_limits;
        (self.warm_view_limit, self.live_view_pressure_limit) = match self.memory_pressure {
            MemoryPressure::Normal => (warm, pressure),
            MemoryPressure::Warning => (warm.min(2), pressure.min(12)),
            MemoryPressure::Critical => (0, pressure.min(4)),
        };
    }

    fn heavy_grace(&self) -> std::time::Duration {
        match self.memory_pressure {
            MemoryPressure::Normal => self.heavy_page.1,
            MemoryPressure::Warning | MemoryPressure::Critical => {
                self.heavy_page.1.min(WARNING_IDLE_GRACE)
            }
        }
    }

    fn idle_grace(&self) -> std::time::Duration {
        match self.memory_pressure {
            MemoryPressure::Normal => self.discard_idle_min,
            MemoryPressure::Warning | MemoryPressure::Critical => {
                self.discard_idle_min.min(WARNING_IDLE_GRACE)
            }
        }
    }
}

pub(super) struct Warmth {
    warm: std::collections::HashSet<ItemId>,
    // The most recent hidden page, kept even when heavy.
    instant: Option<ItemId>,
}

#[derive(Default)]
pub(super) struct CrashState {
    pub(super) crashes: std::collections::HashMap<ItemId, std::time::Instant>,
    pub(super) presentations: std::collections::HashSet<ItemId>,
    /// When the person chose to wait for a page that stopped responding.
    pub(super) unresponsive_waits: std::collections::HashMap<ItemId, std::time::Instant>,
}

impl Shell {
    pub(super) fn apply_performance_setting(&mut self, key: &str, value: &str) {
        if key.starts_with("performance.") || key == "essentials.keep_alive" {
            self.residency.apply_setting(key, value);
            self.maintain_views();
        }
    }

    /// The engine gave up suspending a hidden page: it stays awake until it
    /// is shown again, and its discard grace still applies.
    pub(super) fn on_dormancy_refused(&mut self, id: ItemId, profile: ProfileId, request: u64) {
        if self.profile_of_item(id) != Some(profile)
            || !self.items.tab(id).is_some_and(TabState::has_view)
            || self
                .residency
                .dormant_asked
                .get(&id)
                .is_none_or(|asked| request < *asked)
        {
            return;
        }
        if self.residency.sleep_now.remove(&id) {
            crate::diagnostic!("sleep: manual outcome=engine_refused");
        }
        self.residency.suspend_refused.insert(id);
        self.maintain_views();
    }

    pub(super) fn on_page_memory(&mut self, id: ItemId, profile: ProfileId, bytes: u64) {
        if self.profile_of_item(id) == Some(profile)
            && self.items.tab(id).is_some_and(TabState::has_view)
        {
            self.residency.page_bytes.insert(id, bytes);
        }
    }

    /// A completed load in `id`'s partition: warm a spare for the next page.
    pub(super) fn warm_spare_after_load(&mut self, id: ItemId) {
        self.engine.warm_spare(self.partition_of(id));
        self.residency.spare_activity = Some(std::time::Instant::now());
    }

    pub(super) fn note_browsing_activity(&mut self) {
        if let Some(at) = self.residency.spare_activity.as_mut() {
            *at = std::time::Instant::now();
        }
    }

    /// Lets a waiting spare go once browsing has been quiet for SPARE_IDLE.
    pub(super) fn release_idle_spare(&mut self) {
        if self
            .residency
            .spare_activity
            .is_some_and(|at| at.elapsed() >= SPARE_IDLE)
        {
            self.residency.spare_activity = None;
            self.engine.release_spare();
        }
    }

    pub(super) fn on_memory_pressure(&mut self, pressure: MemoryPressure) {
        if self.residency.memory_pressure != pressure {
            self.residency.memory_pressure = pressure;
            // The engine closes its spare itself under pressure.
            if pressure != MemoryPressure::Normal {
                self.residency.spare_activity = None;
            }
            self.engine.set_memory_pressure(pressure);
            self.residency.update_limits();
            self.maintain_views();
        }
    }

    pub(super) fn invalidate_notification_sleep(&mut self, profile: Option<ProfileId>) {
        if let Some(profile) = profile {
            self.residency.notifications.invalidate(profile);
        } else {
            self.residency.notifications.invalidate_all();
        }
    }

    #[cfg(test)]
    pub(super) fn enable_native_notification_source_for_test(&mut self) {
        self.residency.notifications.native = true;
    }
    #[cfg(test)]
    pub(super) fn disable_native_notification_source_for_test(&mut self) {
        self.residency.notifications.native = false;
    }
    /// Fork (T-785): moves every answered read `by` into the past, so the
    /// next pass asks again as the periodic refresh does. False when the
    /// clock cannot go back that far.
    #[cfg(test)]
    pub(super) fn age_notification_reads_for_test(&mut self, by: std::time::Duration) -> bool {
        for observation in self.residency.notifications.profiles.values_mut() {
            if let Some(checked) = observation.checked {
                let Some(earlier) = checked.checked_sub(by) else {
                    return false;
                };
                observation.checked = Some(earlier);
            }
        }
        true
    }

    fn refresh_notification_sleep(&mut self) {
        if !self.residency.notifications.native {
            return;
        }
        let live: std::collections::HashSet<ProfileId> = self
            .items
            .view_ids()
            .into_iter()
            .filter_map(|id| self.profile_of_item(id))
            .filter(|profile| {
                self.profiles.get(*profile).is_some()
                    && !self.profile_deletion_quarantines(*profile)
            })
            .collect();
        let now = std::time::Instant::now();
        self.residency.notifications.reconcile(&live, now);
        for profile in &live {
            let private = self.incognito_profile(*profile);
            if self.residency.notifications.read_lost(*profile, now) {
                self.residency
                    .notifications
                    .note(*profile, NotificationGate::Lost);
            }
            let Some(request) = self.residency.notifications.begin(*profile, private, now) else {
                continue;
            };
            let profile = *profile;
            let replies = self.residency.notifications.replies.clone();
            let wake = self.self_queue.as_ref().map(|queue| CallbackHandle {
                queue: Arc::downgrade(&queue.inner),
            });
            self.engine.site_permission_snapshot(
                profile,
                Box::new(move |permissions| {
                    use zephium_core::permissions::{RememberedPagePermission, SitePermissionKind};
                    let allowed = permissions
                        .filter(|permissions| {
                            permissions.len() <= zephium_core::permissions::MAX_SITE_PERMISSIONS
                        })
                        .map(|permissions| {
                            permissions
                                .into_iter()
                                .filter(|permission| {
                                    permission.kind == SitePermissionKind::Notifications
                                        && permission.decision == RememberedPagePermission::Allow
                                })
                                .map(|permission| permission.origin)
                                .collect()
                        });
                    let mut held = replies
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if held
                        .get(&profile)
                        .is_none_or(|(prior, _)| request >= *prior)
                        && (held.contains_key(&profile)
                            || held.len() < zephium_core::session::MAX_SESSION_PROFILES)
                    {
                        held.insert(profile, (request, allowed));
                    }
                    drop(held);
                    if let Some(wake) = wake {
                        let _ = wake.dispatch(Command::Tick);
                    }
                }),
            );
        }
        // A synchronous native/fake answer can be used in this same pass.
        self.residency.notifications.reconcile(&live, now);
        for profile in live {
            if let Some(gate) = self.residency.notifications.gate(profile) {
                self.residency.notifications.note(profile, gate);
            }
        }
    }

    fn notification_kept_awake(&self, id: ItemId, established: bool) -> bool {
        let Some(profile) = self.profile_of_item(id) else {
            return self.residency.notifications.native;
        };
        let origin = self.sleep_gate_origin(id);
        self.residency
            .notifications
            .keeps_awake(profile, origin.as_ref(), established)
    }

    fn sleep_gate_origin(&self, id: ItemId) -> Option<zephium_core::permissions::PageOrigin> {
        self.items
            .tab(id)
            .and_then(|tab| tab.url.as_ref())
            .and_then(|url| zephium_core::permissions::PageOrigin::from_url(url).ok())
    }

    /// Fork (T-785): whether a current notification read lists the page's
    /// origin (or the page has none), so it is kept awake for good rather
    /// than until a read still out answers.
    fn notification_granted(&self, id: ItemId) -> bool {
        self.profile_of_item(id).is_some_and(|profile| {
            self.residency
                .notifications
                .grants(profile, self.sleep_gate_origin(id).as_ref())
        })
    }

    fn site_kept_awake(&self, id: ItemId, established: bool) -> bool {
        self.notification_kept_awake(id, established) || self.chosen_kept_awake(id)
    }

    /// Fork (T-785): the person's choices that keep a page awake: a
    /// kept-running Essential or an always-awake site.
    pub(super) fn chosen_kept_awake(&self, id: ItemId) -> bool {
        self.keep_alive_essential(id)
            || self
                .items
                .tab(id)
                .and_then(|tab| tab.url.as_ref())
                .and_then(|url| url.host_str())
                .is_some_and(|host| {
                    self.residency.exceptions.iter().any(|site| {
                        zephium_core::time::site_covers(site, host.trim_end_matches('.'))
                    })
                })
    }

    /// Suspending or discarding would cut off what the person hears, watches
    /// in picture in picture, or sends from a camera or microphone.
    pub(super) fn keeps_running(&self, id: ItemId) -> bool {
        self.items.tab(id).is_some_and(|tab| {
            tab.audio.shown()
                || tab
                    .capture
                    .as_ref()
                    .is_some_and(|(_, state)| state.is_capturing())
        }) || self.media.get(id).is_some_and(|media| media.in_pip)
    }

    /// A page that starts sound, capture or picture in picture wakes now, and
    /// one that stops sleeps on this pass instead of the next.
    pub(super) fn follow_running(&mut self, id: ItemId, was_running: bool) {
        if self.keeps_running(id) != was_running {
            self.maintain_views();
        }
    }

    /// Only a foreground intent may wait for an acknowledged safe close. The
    /// queue is bounded by visible panes and never makes an unsafe page eligible.
    pub(super) fn wait_for_view_capacity(&mut self, id: ItemId, url: String) -> bool {
        if !self.discard_protected_leaves().contains(&id) {
            return false;
        }
        let Some(window) = self.windows.focused() else {
            return false;
        };
        let Some(profile) = self.profile_of_item(id) else {
            return false;
        };
        let (window, space) = (window.id, window.space);
        if let Some(request) = self
            .residency
            .capacity_requests
            .iter_mut()
            .find(|request| request.id == id)
        {
            request.url = url;
            request.profile = profile;
            request.window = window;
            request.space = space;
            request.deadline = std::time::Instant::now() + CAPACITY_WAIT;
        } else {
            if self.residency.capacity_requests.len() >= MAX_VISIBLE_PANES {
                return false;
            }
            self.residency.capacity_requests.push_back(CapacityRequest {
                id,
                profile,
                window,
                space,
                url,
                deadline: std::time::Instant::now() + CAPACITY_WAIT,
            });
        }
        self.rollback_capacity_create(id);
        self.residency.capacity_blocked.remove(&id);
        if let Some(queue) = &self.self_queue {
            queue.schedule_view_capacity(id, std::time::Instant::now() + CAPACITY_WAIT);
        }
        true
    }

    pub(super) fn rollback_capacity_create(&mut self, id: ItemId) {
        self.record_view_retirement(id);
        let title = self.items.tab(id).map(|tab| tab.title.clone());
        self.items.view_creation_failed(id);
        if let Some(title) = title {
            self.items.set_title(id, title);
        }
    }

    pub(super) fn mark_capacity_blocked(&mut self, id: ItemId, url: String) {
        self.rollback_capacity_create(id);
        self.residency.capacity_blocked.insert(id, url);
    }

    pub(super) fn capacity_presentation(&self, id: ItemId) -> Option<zephium_ipc::TabAvailability> {
        if let Some(request) = self
            .residency
            .capacity_requests
            .iter()
            .find(|request| request.id == id)
        {
            Some(zephium_ipc::TabAvailability::WaitingForCapacity {
                url: request.url.clone(),
            })
        } else {
            self.residency
                .capacity_blocked
                .get(&id)
                .map(|url| zephium_ipc::TabAvailability::BlockedByCapacity { url: url.clone() })
        }
    }

    pub(super) fn clear_capacity_status(&mut self, id: ItemId) {
        self.residency.capacity_blocked.remove(&id);
        self.residency
            .capacity_requests
            .retain(|request| request.id != id);
        if let Some(queue) = &self.self_queue {
            queue.cancel_view_capacity(id);
        }
    }

    pub(super) fn on_view_capacity_retry(&mut self, _id: ItemId) {
        self.maintain_views();
    }

    fn retry_capacity_requests(&mut self) {
        let protected = self.discard_protected_leaves();
        let now = std::time::Instant::now();
        let mut pending = std::mem::take(&mut self.residency.capacity_requests);
        while let Some(request) = pending.pop_front() {
            if let Some(queue) = &self.self_queue {
                queue.cancel_view_capacity(request.id);
            }
            if self.profile_of_item(request.id) != Some(request.profile)
                || self.items.tab(request.id).is_none_or(TabState::has_view)
            {
                continue;
            }
            let same_scope = self.windows.focused().is_some_and(|window| {
                window.id == request.window
                    && window.space == request.space
                    && window.profile == request.profile
            });
            if !same_scope || !protected.contains(&request.id) || now >= request.deadline {
                self.residency
                    .capacity_blocked
                    .insert(request.id, request.url);
                self.project_tab(request.id);
            } else if self.items.view_ids().len() < LIVE_VIEW_ABSOLUTE_LIMIT {
                let effects = self.items.navigate(request.id, &request.url);
                self.apply(effects);
                let _ = self.relayout();
                self.project_tab(request.id);
            } else {
                if let Some(queue) = &self.self_queue {
                    queue.schedule_view_capacity(request.id, request.deadline);
                }
                self.residency.capacity_requests.push_back(request);
            }
        }
    }
    pub(super) fn on_view_creation_failed(&mut self, id: ItemId) {
        self.record_view_retirement(id);
        crate::diagnostic!("view-create: native failure or presentation retirement");
        self.zoom.pending.remove(&id);
        self.cancel_pending_presentation(id);
        self.clear_discard_after_retirement(id);
        self.items.view_creation_failed(id);
        if self.https_first_reopen(id) {
            let _ = self.relayout();
            self.project_tab(id);
            return;
        }
        let split_collapsed = self.collapse_failed_split_leaf(id);
        if split_collapsed {
            self.schedule_persist();
        }
        let _ = self.relayout();
        if split_collapsed {
            self.project_items();
        } else {
            self.project_tab(id);
        }
    }

    // Sleeping-tabs model: hidden idle views are suspended, then a
    // bounded set of exact-generation/epoch probes may authorize full native
    // discard. Positive renderer results are only advisory until this actor
    // rechecks URL, loading, visibility, idle age, and the current budget.
    pub(super) fn maintain_views(&mut self) -> bool {
        self.expire_tab_preview(std::time::Instant::now());
        self.prune_mini_windows();
        self.crash
            .crashes
            .retain(|id, _| self.items.tab(*id).is_some());
        self.crash
            .presentations
            .retain(|id| self.items.tab(*id).is_some());
        self.crash
            .unresponsive_waits
            .retain(|id, _| self.items.tab(*id).is_some_and(TabState::has_view));
        self.zoom
            .pending
            .retain(|id, _| self.items.tab(*id).is_some_and(TabState::has_view));
        if self.windows.focused().is_none() {
            return false;
        }
        self.prune_work_pane();
        self.prune_glance();
        self.residency
            .capacity_blocked
            .retain(|id, _| self.items.tab(*id).is_some_and(|tab| !tab.has_view()));
        self.retry_capacity_requests();
        let mut shown: std::collections::HashSet<ItemId> = if self.window_visible {
            let mut shown: std::collections::HashSet<ItemId> = self
                .visible_tree()
                .map(|t| t.tabs().into_iter().collect())
                .unwrap_or_default();
            // A failure in front of the page is what the person is looking
            // at; its view must not go to sleep under it. Nor may the view
            // under Zephium's PDF reader, whose history it keeps (fork).
            shown.extend(
                self.windows
                    .focused()
                    .and_then(|window| window.active)
                    .filter(|id| {
                        self.items
                            .tab(*id)
                            .is_some_and(|tab| tab.has_view() && tab.page_covered())
                    }),
            );
            shown
        } else {
            std::collections::HashSet::new()
        };
        // A mini window is its own window: the main one being minimized
        // does not hide its page.
        shown.extend(self.mini_pages());
        self.residency
            .recent
            .retain(|id| self.items.tab(*id).is_some());
        self.residency
            .last_focus
            .retain(|id, _| self.items.tab(*id).is_some());
        self.residency
            .resident_since
            .retain(|id, _| self.items.tab(*id).is_some_and(TabState::has_view));
        self.residency
            .inactive_since
            .retain(|id, _| self.items.tab(*id).is_some_and(TabState::has_view));
        self.residency
            .page_bytes
            .retain(|id, _| self.items.tab(*id).is_some_and(TabState::has_view));
        self.residency
            .sleep_now
            .retain(|id| self.items.tab(*id).is_some_and(TabState::has_view));
        self.last_visits
            .retain(|id, _| self.items.tab(*id).is_some());
        self.residency.discard_protected_until.retain(|id, until| {
            self.items.tab(*id).is_some() && *until > std::time::Instant::now()
        });

        // A timeout command is ordinary coalescible work and may be displaced
        // during a full lifecycle burst. The maintenance pass independently
        // expires the same fixed set so overload cannot strand all probe slots.
        let expired: Vec<ItemId> = self
            .residency
            .discard_probes
            .iter()
            .filter_map(|(id, state)| match state {
                PendingDiscardProbe::Probing { deadline, .. }
                    if *deadline <= std::time::Instant::now() =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        for id in expired {
            self.residency.discard_probes.remove(&id);
            if let Some(queue) = &self.self_queue {
                queue.cancel_discard_probe(id);
            }
            self.protect_discard_candidate(id);
        }

        // Conceptual visible leaves remain protected even while the OS window
        // is minimized. Dormancy may hide them, but discard must not destroy a
        // split the user expects to reappear atomically.
        let protected = self.discard_protected_leaves();
        self.record_inactive_leaves(&protected, &shown);
        self.refresh_notification_sleep();
        let live_count = self.items.view_ids().len();
        let warm = self.warm_views(&protected);
        self.sample_hidden_page_memory(&shown);
        let invalid_probes: Vec<ItemId> = self
            .residency
            .discard_probes
            .iter()
            .filter_map(|(id, state)| match state {
                PendingDiscardProbe::Probing { committed_url, .. } => {
                    let valid = self.wants_discard(*id, live_count, &warm)
                        && !protected.contains(id)
                        && self.items.tab(*id).is_some_and(|tab| {
                            tab.has_view()
                                && !tab.loading
                                && tab
                                    .url
                                    .as_ref()
                                    .is_some_and(|url| url.as_str() == committed_url)
                        });
                    (!valid).then_some(*id)
                }
                PendingDiscardProbe::Closing { .. } => self.items.tab(*id).is_none().then_some(*id),
            })
            .collect();
        for id in invalid_probes {
            if self.items.tab(id).is_none() {
                self.residency.discard_probes.remove(&id);
                if let Some(queue) = &self.self_queue {
                    queue.cancel_discard_probe(id);
                }
            } else {
                self.cancel_discard_probe(id);
            }
        }
        // Preference/visibility changes can still veto a native close before
        // its final retirement point. Preserve the exact terminal obligation;
        // a cancellation is not a physical-close acknowledgment.
        let cancelled_closes: Vec<(ItemId, DiscardProbeId)> = self
            .residency
            .discard_probes
            .iter()
            .filter_map(|(id, state)| match state {
                PendingDiscardProbe::Closing { probe, .. }
                    if !self.wants_discard(*id, live_count, &warm)
                        || protected.contains(id)
                        || self.items.tab(*id).is_some_and(|tab| tab.loading) =>
                {
                    Some((*id, *probe))
                }
                _ => None,
            })
            .collect();
        for (id, probe) in cancelled_closes {
            self.engine.cancel_discard(id, probe);
        }

        // A refusal lasts while the page could sleep; once it no longer may,
        // the next time it can is asked afresh. Fork (T-785): only a lasting
        // change ends it, and a notification grant only once a read lists
        // it. A read still out or not yet answered (a refused page is not in
        // the sent set, so not established) and a discard check in progress
        // are passing; ending the refusal on them asked the engine again on
        // the next pass, showing the page asleep until it refused once more,
        // over and over.
        let refused = std::mem::take(&mut self.residency.suspend_refused);
        self.residency.suspend_refused = refused
            .into_iter()
            .filter(|id| self.sleep_allowed(*id, &shown) && !self.notification_granted(*id))
            .collect();
        let mut dormant: Vec<ItemId> = self
            .items
            .view_ids()
            .into_iter()
            .filter(|id| {
                self.may_sleep(*id, &shown)
                    && !self.residency.suspend_refused.contains(id)
                    && self.idle_for(*id, self.residency.dormant_min)
            })
            .collect();
        dormant.sort();
        if dormant != self.residency.dormant_sent {
            self.send_dormant(dormant);
        }
        // The grace is short next to the maintenance tick: wake when the next
        // hidden page is due rather than up to a tick late.
        if let Some(queue) = &self.self_queue {
            let now = std::time::Instant::now();
            let next = self
                .items
                .view_ids()
                .into_iter()
                .filter(|id| {
                    self.may_sleep(*id, &shown)
                        && !self.residency.dormant_sent.contains(id)
                        && !self.residency.suspend_refused.contains(id)
                })
                .filter_map(|id| {
                    self.last_view_activity(id)
                        .map(|at| *at + self.residency.dormant_min)
                })
                .filter(|due| *due > now)
                .min();
            if let Some(next) = next {
                queue.schedule_dormancy(next);
            }
        }

        let urgent = self.discard_is_urgent(live_count);
        let capacity = !self.residency.capacity_requests.is_empty();
        // A suspended page is a candidate like any other once its discard
        // grace has passed: suspension saves CPU, only a discard frees its
        // memory. The probe below resumes it first, one wake per discard.
        let mut candidates: Vec<ItemId> = self
            .items
            .view_ids()
            .into_iter()
            .filter(|id| {
                !protected.contains(id)
                    && !self.residency.discard_probes.contains_key(id)
                    // A waiting foreground page may find a page safe now.
                    && (capacity
                        || self
                            .residency
                            .discard_protected_until
                            .get(id)
                            .is_none_or(|until| *until <= std::time::Instant::now()))
                    && self.items.tab(*id).is_some_and(|tab| {
                        tab.has_view() && !tab.loading && tab.url.is_some()
                    })
                    && self.wants_discard(*id, live_count, &warm)
            })
            .collect();
        if urgent {
            // Memory is needed now: free the most with the fewest reloads.
            candidates.sort_by_key(|id| {
                (
                    std::cmp::Reverse(self.residency.page_bytes.get(id).copied()),
                    self.last_view_activity(*id).copied(),
                    *id,
                )
            });
        } else {
            candidates.sort_by_key(|id| (self.last_view_activity(*id).copied(), *id));
        }

        let available =
            MAX_CONCURRENT_DISCARD_PROBES.saturating_sub(self.residency.discard_probes.len());
        for id in candidates.into_iter().take(available) {
            let Some(next) = self.residency.next_discard_probe.checked_add(1) else {
                // Reusing a process-local correlation id could accept a very
                // late callback. Saturation permanently disables new probes.
                break;
            };
            self.residency.next_discard_probe = next;
            let probe = DiscardProbeId(next);
            let deadline = std::time::Instant::now() + self.residency.discard_probe_timeout;
            let Some(committed_url) = self
                .items
                .tab(id)
                .and_then(|tab| tab.url.as_ref())
                .map(ToString::to_string)
            else {
                continue;
            };
            self.residency.discard_probes.insert(
                id,
                PendingDiscardProbe::Probing {
                    probe,
                    committed_url,
                    deadline,
                },
            );
            // A suspended WebView2 cannot reliably execute the DOM query.
            // Replace the desired dormant set first; main-thread FIFO then
            // guarantees resume is requested before the probe evaluation.
            if self.residency.dormant_sent.contains(&id) {
                let mut dormant = self.residency.dormant_sent.clone();
                dormant.retain(|dormant| *dormant != id);
                self.send_dormant(dormant);
            }
            if !self.engine.probe_discard_safety(id, probe) {
                self.residency.discard_probes.remove(&id);
                self.protect_discard_candidate(id);
                continue;
            }
            if let Some(queue) = &self.self_queue {
                queue.schedule_discard_probe(id, probe, deadline);
            }
        }
        self.refresh_frozen(&warm);
        false
    }

    /// Fork (DEC-080): a page frozen in place of an unload, so asleep. It is
    /// hidden, past the sleep time, outside the warm set, and either asked to
    /// freeze (the engine has not refused) or being checked for an unload,
    /// which only wakes it for that check. Kept-awake sites, pages that keep
    /// running and shown pages are never in either set.
    fn frozen_asleep(&self, id: ItemId, warm: &Warmth) -> bool {
        self.residency.freeze_shows_asleep
            && self.residency.sleeping
            // Fork (T-983): a tab put to sleep from its menu shows asleep
            // even while it is still one of the warm recent tabs.
            && (!warm.warm.contains(&id) || self.residency.sleep_now.contains(&id))
            && !self.residency.suspend_refused.contains(&id)
            && (self.residency.dormant_sent.contains(&id)
                || self.residency.discard_probes.contains_key(&id))
            && self.items.tab(id).is_some_and(|tab| {
                tab.has_view() && tab.content == zephium_core::item::TabContent::Web
            })
            && self.idle_for(id, self.residency.idle_grace())
    }

    /// Re-projects every tab that fell asleep frozen or woke since the last
    /// pass, so the tab list dims it or stops dimming it.
    fn refresh_frozen(&mut self, warm: &Warmth) {
        let frozen: std::collections::HashSet<ItemId> = self
            .items
            .view_ids()
            .into_iter()
            .filter(|id| self.frozen_asleep(*id, warm))
            .collect();
        if frozen == self.residency.frozen {
            return;
        }
        let changed: Vec<ItemId> = frozen
            .symmetric_difference(&self.residency.frozen)
            .copied()
            .collect();
        // Fork (T-772): a count only, once per change.
        if frozen.len() != self.residency.frozen.len() {
            crate::diagnostic!("sleep: {} tabs frozen", frozen.len());
        }
        self.residency.frozen = frozen;
        for id in changed {
            if self.items.tab(id).is_some() {
                self.project_tab(id);
            }
        }
    }

    /// Whether the tab list shows `id` asleep while its page stays loaded.
    pub(super) fn shows_frozen(&self, id: ItemId) -> bool {
        self.residency.frozen.contains(&id) && self.items.tab(id).is_some_and(TabState::has_view)
    }

    pub(super) fn discard_protected_leaves(&self) -> std::collections::HashSet<ItemId> {
        let mut protected: std::collections::HashSet<ItemId> = self.mini_pages().collect();
        let Some(window) = self.windows.focused() else {
            return protected;
        };
        if self.active_browser_page().is_some() {
            if let Some(id) = self.work_pane_tab() {
                if self.item_in_scope(id, window.profile, window.space) {
                    protected.insert(id);
                }
            }
        } else if let Some(active) = window.active {
            if self.item_in_scope(active, window.profile, window.space) {
                protected.insert(active);
                if let Some(tree) = &window.splits {
                    if tree.contains(active)
                        && self.pane_in_scope(tree, window.profile, window.space)
                    {
                        protected.extend(tree.tabs());
                    }
                }
            }
        }
        protected
    }

    fn candidate_is_still_discardable(&self, id: ItemId, committed_url: &str) -> bool {
        let live_count = self.items.view_ids().len();
        let protected = self.discard_protected_leaves();
        !protected.contains(&id)
            && self.items.tab(id).is_some_and(|tab| {
                tab.has_view()
                    && !tab.loading
                    && tab
                        .url
                        .as_ref()
                        .is_some_and(|url| url.as_str() == committed_url)
            })
            && self.wants_discard(id, live_count, &self.warm_views(&protected))
    }

    /// Memory is needed now, so idle grace and the warm set no longer apply.
    fn discard_is_urgent(&self, live_count: usize) -> bool {
        self.residency.memory_pressure == MemoryPressure::Critical
            || (self.residency.sleeping
                && (!self.residency.capacity_requests.is_empty()
                    || live_count > self.residency.live_view_pressure_limit))
    }

    /// Policy intent only; the engine probe still vetoes unsafe pages. The
    /// user's choices are honored: kept-awake sites never sleep, and with
    /// sleeping off only critical OS pressure, where the alternative is the
    /// OS killing renderers outright, may still discard. A page that keeps
    /// running is not asked: the probe would refuse it, and over and over.
    fn wants_discard(&self, id: ItemId, live_count: usize, warm: &Warmth) -> bool {
        let kept_awake = if self.residency.sleep_now.contains(&id) {
            self.chosen_kept_awake(id)
        } else {
            self.site_kept_awake(id, false)
        };
        if kept_awake || self.keeps_running(id) {
            return false;
        }
        if self.discard_is_urgent(live_count) {
            return true;
        }
        let heavy = self
            .residency
            .page_bytes
            .get(&id)
            .is_some_and(|bytes| *bytes >= self.residency.heavy_page.0);
        self.residency.sleeping
            && ((!warm.warm.contains(&id) && self.idle_for(id, self.residency.idle_grace()))
                || (heavy
                    && warm.instant != Some(id)
                    && self.idle_for(id, self.residency.heavy_grace())))
    }

    /// The most recently active hidden pages, kept resident for fast switching.
    fn warm_views(&self, protected: &std::collections::HashSet<ItemId>) -> Warmth {
        let mut hidden: Vec<ItemId> = self
            .items
            .view_ids()
            .into_iter()
            .filter(|id| !protected.contains(id) && !self.residency.sleep_now.contains(id))
            .collect();
        hidden.sort_by_key(|id| std::cmp::Reverse((self.last_view_activity(*id).copied(), *id)));
        Warmth {
            instant: hidden.first().copied(),
            warm: hidden
                .into_iter()
                .take(self.residency.warm_view_limit)
                .collect(),
        }
    }

    /// Heavy pages are found by their renderer's footprint; asked for only
    /// while something can act on the answer, at most every half minute.
    fn sample_hidden_page_memory(&mut self, shown: &std::collections::HashSet<ItemId>) {
        if !self.residency.sleeping && self.residency.memory_pressure == MemoryPressure::Normal {
            return;
        }
        let now = std::time::Instant::now();
        if self
            .residency
            .memory_sampled
            .is_some_and(|sampled| now.duration_since(sampled) < MEMORY_SAMPLE_INTERVAL)
        {
            return;
        }
        // A sleeping page does not grow: once measured, it is not asked again.
        let hidden: Vec<ItemId> = self
            .items
            .view_ids()
            .into_iter()
            .filter(|id| {
                !shown.contains(id)
                    && (!self.residency.dormant_sent.contains(id)
                        || !self.residency.page_bytes.contains_key(id))
            })
            .collect();
        if !hidden.is_empty() {
            self.residency.memory_sampled = Some(now);
            self.engine.sample_page_memory(hidden);
        }
    }

    fn protect_discard_candidate(&mut self, id: ItemId) {
        self.residency.discard_protected_until.insert(
            id,
            std::time::Instant::now() + self.residency.discard_protected_retry,
        );
    }

    pub(super) fn cancel_discard_probe(&mut self, id: ItemId) {
        match self.residency.discard_probes.get_mut(&id) {
            Some(PendingDiscardProbe::Closing {
                probe, recreate, ..
            }) => {
                // Cancel before native retirement if possible. Its exact
                // Refused/Discarded result still owns the terminal obligation.
                *recreate = true;
                self.engine.cancel_discard(id, *probe);
            }
            Some(PendingDiscardProbe::Probing { .. }) => {
                self.residency.discard_probes.remove(&id);
                if let Some(queue) = &self.self_queue {
                    queue.cancel_discard_probe(id);
                }
            }
            None => {}
        }
    }

    pub(super) fn recreate_after_inflight_discard(&mut self, id: ItemId) -> bool {
        if let Some(PendingDiscardProbe::Closing {
            probe, recreate, ..
        }) = self.residency.discard_probes.get_mut(&id)
        {
            *recreate = true;
            self.engine.cancel_discard(id, *probe);
            true
        } else {
            false
        }
    }

    pub(super) fn on_discard_probe_timeout(&mut self, id: ItemId, probe: DiscardProbeId) {
        let exact = matches!(
            self.residency.discard_probes.get(&id),
            Some(PendingDiscardProbe::Probing { probe: pending, .. }) if *pending == probe
        );
        if exact {
            crate::diagnostic!("discard: a hidden page did not answer its sleep check in time");
            self.residency.discard_probes.remove(&id);
            self.protect_discard_candidate(id);
            self.maintain_views();
        }
    }

    pub(super) fn on_discard_safety(
        &mut self,
        id: ItemId,
        probe: DiscardProbeId,
        can_discard: bool,
    ) {
        let Some(PendingDiscardProbe::Probing {
            probe: pending,
            committed_url,
            deadline,
        }) = self.residency.discard_probes.get(&id).cloned()
        else {
            return;
        };
        if pending != probe {
            return;
        }
        if let Some(queue) = &self.self_queue {
            queue.cancel_discard_probe(id);
        }
        if !can_discard
            || deadline <= std::time::Instant::now()
            || !self.candidate_is_still_discardable(id, &committed_url)
        {
            self.residency.discard_probes.remove(&id);
            if !can_discard || deadline <= std::time::Instant::now() {
                self.protect_discard_candidate(id);
            }
            self.maintain_views();
            return;
        }

        self.residency.discard_probes.insert(
            id,
            PendingDiscardProbe::Closing {
                probe,
                recreate: false,
                deferred_navigation: None,
                reload_on_refusal: false,
            },
        );
        // Native repeats safety/restoration checks before its physical
        // retirement point. A refused admission leaves this view alive.
        if !self.engine.discard_view(id, probe) {
            if let Some(profile) = self.profile_of_item(id) {
                self.on_view_discard_refused(id, profile, probe);
            } else {
                self.residency.discard_probes.remove(&id);
                self.protect_discard_candidate(id);
            }
        }
    }

    pub(super) fn on_view_discard_refused(
        &mut self,
        id: ItemId,
        profile: ProfileId,
        probe: DiscardProbeId,
    ) {
        let Some(PendingDiscardProbe::Closing {
            probe: pending,
            deferred_navigation,
            recreate,
            reload_on_refusal,
        }) = self.residency.discard_probes.get(&id).cloned()
        else {
            return;
        };
        if pending != probe || self.profile_of_item(id) != Some(profile) {
            return;
        }
        self.residency.discard_probes.remove(&id);
        self.protect_discard_candidate(id);
        let effects = if let Some(input) = deferred_navigation {
            self.items.navigate(id, &input)
        } else if recreate || self.discard_protected_leaves().contains(&id) {
            self.items.ensure_view(id)
        } else {
            Vec::new()
        };
        self.apply(effects);
        if reload_on_refusal && self.items.tab(id).is_some_and(TabState::has_view) {
            let _ = self.engine.reload(id);
        }
        let _ = self.relayout();
        self.maintain_views();
        self.project_tab(id);
    }

    pub(super) fn on_view_discarded(
        &mut self,
        id: ItemId,
        profile: ProfileId,
        probe: DiscardProbeId,
    ) {
        let Some(PendingDiscardProbe::Closing {
            probe: pending,
            recreate,
            deferred_navigation,
            ..
        }) = self.residency.discard_probes.get(&id).cloned()
        else {
            return;
        };
        if pending != probe || self.profile_of_item(id) != Some(profile) {
            return;
        }
        self.zoom.pending.remove(&id);
        self.cancel_pending_presentation(id);
        self.residency.discard_probes.remove(&id);
        self.record_view_retirement(id);
        if !self.items.mark_view_discarded(id) {
            return;
        }

        let mut effects = if let Some(input) = deferred_navigation {
            self.items.navigate(id, &input)
        } else if recreate || self.discard_protected_leaves().contains(&id) {
            self.items.ensure_view(id)
        } else {
            Vec::new()
        };
        // If a split/focus change happened between native acknowledgement and
        // this actor turn, the final visibility check wins.
        if effects.is_empty() && self.discard_protected_leaves().contains(&id) {
            effects.extend(self.items.ensure_view(id));
        }
        self.apply(effects);
        let _ = self.relayout();
        self.maintain_views();
        self.project_tab(id);
    }

    fn idle_for(&self, id: ItemId, min: std::time::Duration) -> bool {
        if self.residency.sleep_now.contains(&id) {
            return true;
        }
        // A fresh background page has never been focused. Its actual view
        // residency starts the grace, without making it recently selected.
        // Recreating a view also starts a fresh grace for that document.
        self.last_view_activity(id)
            .is_some_and(|time| time.elapsed() >= min)
    }

    fn last_view_activity(&self, id: ItemId) -> Option<&std::time::Instant> {
        self.residency
            .last_focus
            .get(&id)
            .into_iter()
            .chain(self.residency.resident_since.get(&id))
            .chain(self.residency.inactive_since.get(&id))
            .max()
    }

    pub(super) fn record_view_creation(&mut self, id: ItemId) {
        self.residency.inactive_since.remove(&id);
        self.residency
            .resident_since
            .insert(id, std::time::Instant::now());
    }

    fn minimized_active_page(&self, id: ItemId) -> bool {
        if self.window_visible {
            return false;
        }
        let Some(window) = self.windows.focused() else {
            return false;
        };
        let active = if self.active_browser_page().is_some() {
            self.work_pane
                .as_ref()
                .filter(|pane| pane.window == window.id)
                .and_then(|_| self.work_pane_tab())
        } else {
            window.active
        };
        active == Some(id) && self.item_in_scope(id, window.profile, window.space)
    }

    /// Whether a live page could be asked to sleep, idle time aside.
    fn may_sleep(&self, id: ItemId, shown: &std::collections::HashSet<ItemId>) -> bool {
        self.sleep_allowed(id, shown)
            && (self.residency.sleep_now.contains(&id)
                || !self.notification_kept_awake(id, self.residency.dormant_sent.contains(&id)))
            && !self.residency.discard_probes.contains_key(&id)
    }

    /// Fork (T-785): `may_sleep` apart from the notification gate and a
    /// discard check in progress, which can hold a page awake for a moment.
    fn sleep_allowed(&self, id: ItemId, shown: &std::collections::HashSet<ItemId>) -> bool {
        self.residency.sleeping
            && !self.chosen_kept_awake(id)
            && !self.keeps_running(id)
            && !shown.contains(&id)
            && !self.minimized_active_page(id)
            && self
                .items
                .tab(id)
                .is_some_and(|tab| tab.has_view() && !tab.loading && tab.url.is_some())
    }

    /// Replaces the engine's desired dormant set under a new request number.
    fn send_dormant(&mut self, dormant: Vec<ItemId>) {
        self.residency.dormant_request += 1;
        let request = self.residency.dormant_request;
        self.residency
            .dormant_asked
            .retain(|id, _| dormant.contains(id));
        for id in &dormant {
            self.residency.dormant_asked.entry(*id).or_insert(request);
        }
        self.residency.dormant_sent = dormant.clone();
        self.engine.set_dormant(dormant, request);
    }

    pub(super) fn record_view_retirement(&mut self, id: ItemId) {
        self.tab_previews.invalidate_capture(id);
        self.residency.resident_since.remove(&id);
        self.residency.inactive_since.remove(&id);
        self.residency.suspend_refused.remove(&id);
        self.residency.sleep_now.remove(&id);
        self.forget_view_protection(id);
    }

    fn record_inactive_leaves(
        &mut self,
        protected: &std::collections::HashSet<ItemId>,
        shown: &std::collections::HashSet<ItemId>,
    ) {
        let now = std::time::Instant::now();
        // A visible document can be read for hours. Its background grace starts
        // when it leaves a split/Work/foreground surface, not at activation.
        // Minimization starts dormancy age while keeping those leaves protected
        // from full discard; later conceptual focus changes also start a grace.
        for id in self
            .residency
            .last_protected
            .difference(protected)
            .chain(self.residency.last_shown.difference(shown))
        {
            if self.items.tab(*id).is_some_and(TabState::has_view) {
                self.residency.inactive_since.insert(*id, now);
                if let Some(profile) = self.profile_of_item(*id) {
                    self.residency.notifications.invalidate(profile);
                }
            }
        }
        self.residency.last_protected = protected.clone();
        self.residency.last_shown = shown.clone();
    }

    /// A shown tab's crash is said in its pane. A hidden one (often reclaimed
    /// by the system for memory) just sleeps and reloads when opened.
    fn retire_crashed_view(&mut self, id: ItemId, shown: bool) {
        // Renderer death is physical retirement proof and supersedes an
        // unfinished discard. Its old terminal callback may never arrive.
        self.clear_discard_after_retirement(id);
        self.record_view_retirement(id);
        self.zoom.pending.remove(&id);
        self.items.mark_view_discarded(id);
        if shown {
            self.crash.presentations.insert(id);
        } else {
            self.crash.presentations.remove(&id);
        }
    }

    fn clear_discard_after_retirement(&mut self, id: ItemId) {
        self.residency.discard_probes.remove(&id);
        if let Some(queue) = &self.self_queue {
            queue.cancel_discard_probe(id);
        }
    }

    // One automatic relaunch per crash burst: a second death inside the
    // window means the page kills its web process deterministically, and a
    // reload loop would peg the machine.
    pub(super) fn on_crashed(&mut self, id: ItemId) {
        const RETRY_WINDOW: std::time::Duration = std::time::Duration::from_secs(30);
        if self.items.tab(id).is_none() {
            return;
        }
        self.cancel_pending_presentation(id);
        self.cancel_discard_probe(id);
        self.pending_screenshot.remove(&id);
        // `Crashed` is emitted only after the engine has physically removed
        // and revoked the exact native-view generation. Sending a second,
        // id-only close here could be reordered behind recovery and destroy
        // the replacement generation.
        let active = self.windows.focused().and_then(|window| window.active);
        // A mini window shows its page whatever the main window shows.
        let visible = active == Some(id)
            || self.work_pane_shows(id)
            || self.mini_window_of(id).is_some()
            || self.overlay_page(id);
        self.retire_crashed_view(id, visible);
        self.items.set_loading(id, false);
        let recent = self
            .crash
            .crashes
            .insert(id, std::time::Instant::now())
            .is_some_and(|t| t.elapsed() < RETRY_WINDOW);
        let effects = if !recent && visible {
            self.items.ensure_view(id)
        } else {
            Vec::new()
        };
        self.apply(effects);
        if visible {
            let _ = self.relayout();
            self.maintain_views();
        }
        // Crash status is runtime truth, not useful session state. Avoid a
        // full O(items) snapshot/relayout for every hidden WebKit view when a
        // shared renderer process reports a burst of per-view terminations.
        self.project_tab(id);
    }

    pub(super) fn on_profile_process_exit(&mut self, profile: ProfileId, ids: Vec<ItemId>) {
        const RETRY_WINDOW: std::time::Duration = std::time::Duration::from_secs(30);
        let visible_order: Vec<ItemId> = self
            .visible_tree()
            .map(|tree| tree.tabs())
            .unwrap_or_default();
        let mut visible: std::collections::HashSet<ItemId> =
            visible_order.iter().copied().collect();
        visible.extend(self.mini_pages());
        let mut suppressed_visible = std::collections::HashSet::new();
        let mut effects = Vec::new();
        for id in ids {
            if self.profile_of_item(id) != Some(profile) {
                continue;
            }
            self.cancel_pending_presentation(id);
            self.cancel_discard_probe(id);
            let repeated = self
                .crash
                .crashes
                .insert(id, std::time::Instant::now())
                .is_some_and(|time| time.elapsed() < RETRY_WINDOW);
            self.retire_crashed_view(id, visible.contains(&id));
            // A browser-process loss can report hundreds of tabs at once.
            // Recreate every currently visible split leaf, because native
            // layout admission requires a live token for every leaf. Hidden
            // tabs still recover lazily, avoiding a process/controller storm.
            if visible.contains(&id) && !repeated {
                effects.extend(self.items.ensure_view(id));
            } else if visible.contains(&id) {
                suppressed_visible.insert(id);
            }
        }
        if self
            .windows
            .focused()
            .and_then(|window| window.active)
            .is_some_and(|active| suppressed_visible.contains(&active))
        {
            // A repeatedly crashing active leaf has no native token. Focus a
            // successfully recreated sibling so layout collapses to that live
            // leaf until the protected tab is explicitly activated again.
            if let Some(replacement) = visible_order.into_iter().find(|id| {
                !suppressed_visible.contains(id)
                    && self.items.tab(*id).is_some_and(TabState::has_view)
            }) {
                if let Some(window) = self.windows.focused_mut() {
                    window.active = Some(replacement);
                }
                self.items.set_lifecycle(replacement, Lifecycle::Active);
                self.touch(replacement);
            }
        }
        self.commit(effects);
    }

    pub(super) fn touch(&mut self, id: ItemId) {
        self.residency.sleep_now.remove(&id);
        self.cancel_discard_probe(id);
        self.residency
            .last_focus
            .insert(id, std::time::Instant::now());
    }
}

#[cfg(test)]
mod notification_sleep_tests {
    use super::*;

    #[test]
    fn a_valid_negative_refresh_does_not_wake_established_dormancy_but_invalidation_does() {
        let now = std::time::Instant::now();
        let profile = ProfileId::from(1);
        let live = std::collections::HashSet::from([profile]);
        let origin =
            zephium_core::permissions::PageOrigin::parse_exact("https://mail.example").unwrap();
        let mut state = NotificationSleepState {
            native: true,
            ..Default::default()
        };
        let first = state.begin(profile, false, now).unwrap();
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (first, Some(Default::default())));
        state.reconcile(&live, now);
        let refresh = state
            .begin(profile, false, now + NOTIFICATION_REFRESH)
            .unwrap();
        assert!(
            !state.keeps_awake(profile, Some(&origin), true),
            "unchanged background refresh does not wake a dormant page"
        );
        assert!(
            state.keeps_awake(profile, Some(&origin), false),
            "fresh admission waits for the current observation"
        );
        state.invalidate(profile);
        assert!(state.keeps_awake(profile, Some(&origin), true));
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (refresh, Some(Default::default())));
        state.reconcile(&live, now);
        assert!(
            state.keeps_awake(profile, Some(&origin), true),
            "an invalidated in-flight result cannot restore authority"
        );
        let fresh = state
            .begin(profile, false, now + NOTIFICATION_REFRESH)
            .unwrap();
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (fresh, Some(Default::default())));
        state.reconcile(&live, now + NOTIFICATION_REFRESH);
        state.next = u64::MAX;
        assert!(state
            .begin(profile, false, now + NOTIFICATION_REFRESH * 2)
            .is_none());
        assert!(
            state.keeps_awake(profile, Some(&origin), false),
            "generation exhaustion cannot reuse an old negative observation"
        );
    }

    #[test]
    fn invalidated_or_retired_native_results_cannot_restore_sleep_authority() {
        let now = std::time::Instant::now();
        let profile = ProfileId::from(1);
        let mut live = std::collections::HashSet::from([profile]);
        let mut state = NotificationSleepState {
            native: true,
            ..Default::default()
        };
        let first = state.begin(profile, false, now).unwrap();
        state.invalidate(profile);
        assert!(
            state.begin(profile, false, now).is_none(),
            "an unresolved native read retains its reservation"
        );
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (first, Some(Default::default())));
        state.reconcile(&live, now);
        assert!(state.keeps_awake(profile, None, false));
        let second = state.begin(profile, false, now).unwrap();
        assert_ne!(first, second);
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (first, Some(Default::default())));
        state.reconcile(&live, now);
        assert!(
            state.keeps_awake(profile, None, false),
            "an old generation cannot stand in for a fresh observation"
        );
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (second, Some(Default::default())));
        state.reconcile(&live, now);
        let origin =
            zephium_core::permissions::PageOrigin::parse_exact("https://mail.example").unwrap();
        assert!(!state.keeps_awake(profile, Some(&origin), false));
        let third = state
            .begin(profile, false, now + NOTIFICATION_REFRESH)
            .unwrap();
        live.clear();
        state.reconcile(&live, now);
        assert!(state.profiles[&profile].pending);
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (third, Some(Default::default())));
        state.reconcile(&live, now);
        assert!(state.profiles.is_empty());
    }

    #[test]
    fn pending_notification_reads_stay_bounded_through_invalidation_and_profile_retirement() {
        let now = std::time::Instant::now();
        let mut state = NotificationSleepState {
            native: true,
            ..Default::default()
        };
        for id in 1..=zephium_core::session::MAX_SESSION_PROFILES {
            assert!(state
                .begin(ProfileId::from(id as u128), false, now)
                .is_some());
        }
        for _ in 0..100 {
            state.invalidate_all();
            state.reconcile(&Default::default(), now);
            assert!(state.begin(ProfileId::from(999), false, now).is_none());
        }
        assert_eq!(
            state.profiles.len(),
            zephium_core::session::MAX_SESSION_PROFILES
        );
        state.next = u64::MAX;
        assert!(state.begin(ProfileId::from(999), false, now).is_none());
    }

    // Fork (T-772)
    #[test]
    fn a_read_that_never_answers_is_asked_again_and_its_late_reply_is_ignored() {
        let now = std::time::Instant::now();
        let profile = ProfileId::from(1);
        let live = std::collections::HashSet::from([profile]);
        let origin =
            zephium_core::permissions::PageOrigin::parse_exact("https://mail.example").unwrap();
        let mut state = NotificationSleepState {
            native: true,
            ..Default::default()
        };
        let lost = state.begin(profile, false, now).unwrap();
        let soon = now + NOTIFICATION_PENDING_TIMEOUT / 2;
        state.reconcile(&live, soon);
        assert!(
            state.begin(profile, false, soon).is_none(),
            "a read still within its time keeps its reservation"
        );
        let late = now + NOTIFICATION_PENDING_TIMEOUT;
        state.reconcile(&live, late);
        assert!(state.read_lost(profile, late));
        let retry = state
            .begin(profile, false, late)
            .expect("a lost read is asked again");
        assert_ne!(lost, retry);
        assert_eq!(state.profiles.len(), 1, "the profile keeps one slot");
        // The lost read answers late with a list that would wake the page.
        state.replies.lock().unwrap().insert(
            profile,
            (
                lost,
                Some(std::collections::HashSet::from([origin.clone()])),
            ),
        );
        state.reconcile(&live, late);
        assert!(state.profiles[&profile].pending, "a stale reply is ignored");
        assert!(state.keeps_awake(profile, Some(&origin), false));
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (retry, Some(Default::default())));
        state.reconcile(&live, late);
        assert!(
            !state.keeps_awake(profile, Some(&origin), false),
            "the retry's answer lets the page sleep"
        );
        assert!(state.gate(profile) == Some(NotificationGate::Read(0)));
        assert_eq!(state.profiles[&profile].lost, 0);
    }

    // Fork (T-785)
    #[test]
    fn only_a_valid_answered_read_grants_a_page_for_good() {
        let now = std::time::Instant::now();
        let profile = ProfileId::from(1);
        let live = std::collections::HashSet::from([profile]);
        let origin =
            zephium_core::permissions::PageOrigin::parse_exact("https://mail.example").unwrap();
        let other =
            zephium_core::permissions::PageOrigin::parse_exact("https://other.example").unwrap();
        assert!(!NotificationSleepState::default().grants(profile, Some(&origin)));
        let mut state = NotificationSleepState {
            native: true,
            ..Default::default()
        };
        assert!(!state.grants(profile, Some(&origin)), "never read");
        let first = state.begin(profile, false, now).unwrap();
        assert!(
            !state.grants(profile, Some(&origin)),
            "a read still out says nothing yet"
        );
        assert!(
            state.keeps_awake(profile, Some(&origin), false),
            "though it keeps a page not yet asleep awake meanwhile"
        );
        state.replies.lock().unwrap().insert(
            profile,
            (
                first,
                Some(std::collections::HashSet::from([origin.clone()])),
            ),
        );
        state.reconcile(&live, now);
        assert!(state.grants(profile, Some(&origin)));
        assert!(!state.grants(profile, Some(&other)));
        assert!(
            state.grants(profile, None),
            "a page without an origin stays awake"
        );
        // A periodic refresh keeps the last answer while it is out.
        let refresh = state
            .begin(profile, false, now + NOTIFICATION_REFRESH)
            .unwrap();
        assert!(state.grants(profile, Some(&origin)));
        assert!(!state.grants(profile, Some(&other)));
        state.invalidate(profile);
        assert!(!state.grants(profile, Some(&origin)), "invalidated");
        state.replies.lock().unwrap().insert(
            profile,
            (
                refresh,
                Some(std::collections::HashSet::from([origin.clone()])),
            ),
        );
        state.reconcile(&live, now);
        assert!(
            !state.grants(profile, Some(&origin)),
            "the answer to an invalidated read says nothing"
        );
        let unreadable = state.begin(profile, false, now).unwrap();
        state
            .replies
            .lock()
            .unwrap()
            .insert(profile, (unreadable, None));
        state.reconcile(&live, now);
        assert!(!state.grants(profile, Some(&origin)), "unreadable");
        assert!(
            state.keeps_awake(profile, Some(&origin), true),
            "an unreadable read still keeps every page awake"
        );
    }

    // Fork (T-772)
    #[test]
    fn lost_reads_per_profile_stay_bounded() {
        let mut now = std::time::Instant::now();
        let profile = ProfileId::from(1);
        let live = std::collections::HashSet::from([profile]);
        let mut state = NotificationSleepState {
            native: true,
            ..Default::default()
        };
        assert!(state.begin(profile, false, now).is_some());
        for _ in 0..MAX_LOST_NOTIFICATION_READS {
            now += NOTIFICATION_PENDING_TIMEOUT;
            state.reconcile(&live, now);
            assert!(state.begin(profile, false, now).is_some());
        }
        now += NOTIFICATION_PENDING_TIMEOUT;
        assert!(!state.read_lost(profile, now));
        assert!(
            state.begin(profile, false, now).is_none(),
            "past the cap the profile waits for an answer as before"
        );
    }
}
