//! The visible agent tab of an outside AI app (T-1089): one normal tab per
//! app, opened in the background of the front window, that the person can see
//! and stop. The registry holds only which tab belongs to which app; the tab
//! itself is an ordinary tab and stays open when the app loses it.
//!
//! Diagnostics lines name outcomes only, never ids, labels or URLs.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use tauri::Manager as _;
use tokio::sync::watch;
use zephium_core::ids::{ItemId, ProfileId, SpaceId};
use zephium_core::ports::store::Store as _;
use zephium_ipc::{ItemsState, McpServerAgentTabV1, ProfileKindView};
use zephium_mcp::server::approvals::Broker;
use zephium_mcp::server::policy::Area;
use zephium_work_composition::page_assist::app_tools::ToolRefusal;

use super::commands::{McpServerAgentTabs, AGENT_TABS_EVENT};
use super::{approvals_ui, line, lock, STATE};
use crate::MAIN_LABEL;

/// Longest address an app may open, in bytes.
const MAX_URL: usize = 8192;
/// How long opening a tab may take.
const OPEN_WAIT: Duration = Duration::from_secs(4);
/// A tab just opened may not be listed yet; this long it is not called closed.
const LIST_GRACE: Duration = Duration::from_secs(5);
/// Shown when the app row cannot be read.
const UNKNOWN_LABEL: &str = "-";

/// The tabs a profile lists: tab id and Space id.
type Listed = Vec<(String, String)>;

struct Entry {
    profile: ProfileId,
    tab: String,
    space: String,
    opened: Instant,
    /// The tab was listed at least once, so a list without it means closed.
    seen: bool,
    /// Never sent on: dropping the entry ends the calls that hold the tab.
    held: watch::Sender<()>,
}

/// Which tab belongs to which app, at most one per app.
#[derive(Default)]
struct Registry {
    entries: HashMap<String, Entry>,
    /// Counts the stops, so a tab whose opening a stop overtook is not kept.
    stops: u64,
}

impl Registry {
    /// Records the app's tab in place of an earlier one. `false` when
    /// something was stopped since `stops` was read.
    fn record(
        &mut self,
        app_id: &str,
        profile: ProfileId,
        tab: String,
        space: String,
        stops: u64,
        now: Instant,
    ) -> bool {
        if self.stops != stops {
            return false;
        }
        self.entries.insert(
            app_id.to_owned(),
            Entry {
                profile,
                tab,
                space,
                opened: now,
                seen: false,
                held: watch::channel(()).0,
            },
        );
        true
    }

    fn forget(&mut self, app_id: &str) -> bool {
        self.stops = self.stops.wrapping_add(1);
        self.entries.remove(app_id).is_some()
    }

    fn forget_all(&mut self) -> usize {
        self.stops = self.stops.wrapping_add(1);
        self.entries.drain().count()
    }

    fn app_of(&self, tab: &str) -> Option<String> {
        self.entries
            .iter()
            .find(|(_, entry)| entry.tab == tab)
            .map(|(app_id, _)| app_id.clone())
    }

    fn profiles(&self) -> Vec<ProfileId> {
        let mut found: Vec<ProfileId> = Vec::new();
        for entry in self.entries.values() {
            if !found.contains(&entry.profile) {
                found.push(entry.profile);
            }
        }
        found
    }

    /// Drops the entries of `profile` whose tab `listed` no longer has, and
    /// follows the others to their Space. Returns how many were dropped.
    fn reconcile(&mut self, profile: ProfileId, listed: &Listed, now: Instant) -> usize {
        let before = self.entries.len();
        self.entries.retain(|_, entry| {
            if entry.profile != profile {
                return true;
            }
            match listed.iter().find(|(tab, _)| *tab == entry.tab) {
                Some((_, space)) => {
                    entry.seen = true;
                    entry.space.clone_from(space);
                    true
                }
                None => !entry.seen && now.saturating_duration_since(entry.opened) < LIST_GRACE,
            }
        });
        before - self.entries.len()
    }
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);
/// Opening is one at a time, so two calls of one app never open two tabs.
static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What the front window shows, from its last sidebar projection.
#[derive(Clone)]
struct Front {
    profile: ProfileId,
    space: String,
}

static FRONT: Mutex<Option<Front>> = Mutex::new(None);

fn front_of(state: &ItemsState) -> Option<Front> {
    let profile = state
        .profile
        .as_ref()
        .filter(|profile| profile.kind != ProfileKindView::Incognito)?;
    Some(Front {
        profile: ProfileId::parse(&profile.id)?,
        space: state.active_space_id.clone()?,
    })
}

/// Follows each sidebar projection: the front Space, and agent tabs the
/// person closed. Called after the Ask tab registry took the projection.
pub(super) fn observe_items(state: &ItemsState) {
    *lock(&FRONT) = front_of(state);
    refresh();
}

/// Drops the entries whose tab is gone.
fn refresh() {
    let profiles = lock(&REGISTRY).profiles();
    let mut dropped = 0;
    for profile in profiles {
        let listed: Listed = crate::page_assist::all_tabs(&profile)
            .into_iter()
            .map(|tab| (tab.id, tab.space))
            .collect();
        dropped += lock(&REGISTRY).reconcile(profile, &listed, Instant::now());
    }
    if dropped > 0 {
        line(format_args!("mcp: agent_tab closed count={dropped}"));
        emit();
    }
}

/// The address an app asked for, if a tab may open it.
fn checked_url(url: &str) -> Result<tauri::Url, ToolRefusal> {
    if url.len() > MAX_URL {
        return Err(ToolRefusal::Invalid);
    }
    tauri::Url::parse(url)
        .ok()
        .filter(|parsed| {
            matches!(parsed.scheme(), "http" | "https")
                && parsed.as_str().len() <= MAX_URL
                && zephium_core::navigation::is_allowed(parsed)
        })
        .ok_or(ToolRefusal::Invalid)
}

/// Loads `url` in the app's agent tab, or opens one in the background of the
/// front window, and answers the tab id. The shell navigates only tabs of the
/// front Space, so when the person went to another Space a new tab opens
/// there and becomes the agent tab; the earlier one stays open.
pub(super) async fn open_or_reuse(
    app_id: &str,
    profile: ProfileId,
    url: &str,
) -> Result<String, ToolRefusal> {
    let opened = open_checked(app_id, profile, url).await;
    let result = match &opened {
        Ok((_, true)) => "reused",
        Ok((_, false)) => "opened",
        Err(ToolRefusal::Private) => "private_window",
        Err(ToolRefusal::Invalid) => "invalid",
        Err(_) => "unavailable",
    };
    line(format_args!("mcp: agent_tab open result={result}"));
    opened.map(|(tab, _)| tab)
}

/// The tab id, and whether the tab was there before.
async fn open_checked(
    app_id: &str,
    profile: ProfileId,
    url: &str,
) -> Result<(String, bool), ToolRefusal> {
    if crate::private_window::private_in_front() {
        return Err(ToolRefusal::Private);
    }
    let url = checked_url(url)?;
    let state = STATE.get().ok_or(ToolRefusal::Unavailable)?;
    let _turn = OPENING.lock().await;
    refresh();
    // Waiting for the turn may have taken a while.
    if crate::private_window::private_in_front() {
        return Err(ToolRefusal::Private);
    }
    let front = lock(&FRONT)
        .clone()
        .filter(|front| front.profile == profile)
        .ok_or(ToolRefusal::Unavailable)?;
    let (stops, held) = {
        let registry = lock(&REGISTRY);
        let held = registry
            .entries
            .get(app_id)
            .filter(|entry| entry.profile == profile && entry.space == front.space)
            .map(|entry| entry.tab.clone());
        (registry.stops, held)
    };
    let handle = state
        .app
        .try_state::<zephium_app::Handle>()
        .ok_or(ToolRefusal::Unavailable)?;
    if let Some(tab) = held {
        let id = ItemId::parse(&tab).ok_or(ToolRefusal::Unavailable)?;
        let sent = handle.dispatch(zephium_app::Command::Navigate {
            id,
            input: url.into(),
        });
        return if sent {
            Ok((tab, true))
        } else {
            Err(ToolRefusal::Unavailable)
        };
    }
    let space = SpaceId::parse(&front.space).ok_or(ToolRefusal::Unavailable)?;
    let tab = tokio::time::timeout(
        OPEN_WAIT,
        handle.open_tab(profile, space, None, url.into(), false),
    )
    .await
    .ok()
    .flatten()
    .ok_or(ToolRefusal::Unavailable)?
    .to_string();
    let recorded = lock(&REGISTRY).record(
        app_id,
        profile,
        tab.clone(),
        front.space,
        stops,
        Instant::now(),
    );
    if !recorded {
        return Err(ToolRefusal::Unavailable);
    }
    emit();
    Ok((tab, false))
}

/// The app's agent tab, while the person keeps it open.
pub(super) fn tab_of(app_id: &str) -> Option<String> {
    refresh();
    lock(&REGISTRY)
        .entries
        .get(app_id)
        .map(|entry| entry.tab.clone())
}

/// Runs `work` for as long as the app holds its agent tab. Without a tab, and
/// when the tab is stopped, replaced or closed meanwhile, it is `NotFound` and
/// `work` is dropped. Every browse call on the tab goes through here: this is
/// what the Stop button ends.
pub(super) async fn while_held<T>(
    app_id: &str,
    work: impl Future<Output = Result<T, ToolRefusal>>,
) -> Result<T, ToolRefusal> {
    let held = lock(&REGISTRY)
        .entries
        .get(app_id)
        .map(|entry| entry.held.subscribe());
    until_dropped(held.ok_or(ToolRefusal::NotFound)?, work).await
}

async fn until_dropped<T>(
    mut held: watch::Receiver<()>,
    work: impl Future<Output = Result<T, ToolRefusal>>,
) -> Result<T, ToolRefusal> {
    tokio::select! {
        biased;
        _ = held.changed() => Err(ToolRefusal::NotFound),
        done = work => done,
    }
}

/// The app loses its agent tab; the tab stays open for the person.
pub(super) fn forget(app_id: &str) {
    if lock(&REGISTRY).forget(app_id) {
        emit();
    }
}

/// Every app loses its agent tab (AI access off, Stop all, a private window).
pub(super) fn forget_all() {
    let count = lock(&REGISTRY).forget_all();
    if count > 0 {
        line(format_args!("mcp: agent_tab forgotten count={count}"));
        emit();
    }
}

/// The Stop button of an agent tab: the app loses the tab, its running browse
/// calls end and its waiting browse approvals are denied. `false` when `tab`
/// is no agent tab.
pub(super) fn stop(tab: &str) -> bool {
    let app_id = {
        let mut registry = lock(&REGISTRY);
        let app_id = registry.app_of(tab);
        if let Some(app_id) = &app_id {
            registry.forget(app_id);
        }
        app_id
    };
    let Some(app_id) = app_id else {
        return false;
    };
    let denied = STATE.get().map_or(0, |state| {
        deny_browse(&state.broker, &app_id, &area_of, Instant::now())
    });
    line(format_args!("mcp: agent_tab stopped approvals={denied}"));
    if denied > 0 {
        approvals_ui::emit();
    }
    emit();
    true
}

fn area_of(tool: &str) -> Option<Area> {
    super::catalog::entry(tool).map(|entry| entry.area)
}

/// Denies the app's waiting browse requests; mail and calendar ones stay.
fn deny_browse(
    broker: &Broker,
    app_id: &str,
    area: &dyn Fn(&str) -> Option<Area>,
    now: Instant,
) -> usize {
    broker
        .pending(now)
        .into_iter()
        .filter(|request| request.app_id == app_id && area(&request.tool) == Some(Area::Browse))
        .filter(|request| broker.decide(&request.id, false, now).is_ok())
        .count()
}

/// The agent tabs for the tab badge, each with its app's name.
pub(super) fn views() -> Vec<McpServerAgentTabV1> {
    let Some(state) = STATE.get() else {
        return Vec::new();
    };
    let tabs: Vec<(String, String)> = lock(&REGISTRY)
        .entries
        .iter()
        .map(|(app_id, entry)| (app_id.clone(), entry.tab.clone()))
        .collect();
    let mut views: Vec<McpServerAgentTabV1> = tabs
        .into_iter()
        .map(|(app_id, tab)| McpServerAgentTabV1 {
            tab,
            app_label: state
                .store
                .find_mcp_app(app_id)
                .flatten()
                .map_or_else(|| UNKNOWN_LABEL.to_owned(), |app| app.label),
        })
        .collect();
    views.sort_by(|a, b| a.tab.cmp(&b.tab));
    views
}

/// Sends the current list to the main window. It is queued, so it is safe to
/// call from the actor's thread, a session task or a command.
fn emit() {
    let Some(state) = STATE.get() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let list = McpServerAgentTabs(views());
        crate::emit_to_privileged(&state.app, MAIN_LABEL, AGENT_TABS_EVENT, &list);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zephium_mcp::server::approvals::Preview;

    const A: &str = "0123456789abcdef01234567";
    const B: &str = "fedcba987654321012345678";

    fn add(registry: &mut Registry, app: &str, profile: ProfileId, tab: &str, now: Instant) {
        let stops = registry.stops;
        assert!(registry.record(app, profile, tab.to_owned(), "s1".to_owned(), stops, now));
    }

    fn listed(tabs: &[(&str, &str)]) -> Listed {
        tabs.iter()
            .map(|(tab, space)| ((*tab).to_owned(), (*space).to_owned()))
            .collect()
    }

    #[test]
    fn only_ordinary_web_addresses_open() {
        for url in ["https://example.com/a?b=c", "http://example.com"] {
            assert!(checked_url(url).is_ok(), "{url}");
        }
        for url in [
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "data:text/html,hi",
            "zephium://settings",
            "zephium:settings",
            "ftp://example.com/",
            "about:blank",
            "https://user:secret@example.com/",
            "example.com",
            "",
        ] {
            assert_eq!(checked_url(url), Err(ToolRefusal::Invalid), "{url}");
        }
    }

    #[test]
    fn an_address_is_at_most_8192_bytes() {
        let base = "https://example.com/";
        let fits = format!("{base}{}", "a".repeat(MAX_URL - base.len()));
        assert!(checked_url(&fits).is_ok());
        assert_eq!(checked_url(&format!("{fits}a")), Err(ToolRefusal::Invalid));
        // Short as sent, too long once escaped.
        let grows = format!("{base}{}", "\u{e9}".repeat(MAX_URL / 3));
        assert!(grows.len() <= MAX_URL);
        assert_eq!(checked_url(&grows), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn an_app_has_at_most_one_tab() {
        let mut registry = Registry::default();
        let (profile, now) = (ProfileId::generate(), Instant::now());
        add(&mut registry, A, profile, "t1", now);
        add(&mut registry, A, profile, "t2", now);
        add(&mut registry, B, profile, "t3", now);
        assert_eq!(registry.entries.len(), 2);
        assert_eq!(registry.app_of("t1"), None);
        assert_eq!(registry.app_of("t2").as_deref(), Some(A));
        assert_eq!(registry.app_of("t3").as_deref(), Some(B));
    }

    #[test]
    fn a_closed_tab_is_dropped_and_a_moved_one_followed() {
        let mut registry = Registry::default();
        let (profile, other) = (ProfileId::generate(), ProfileId::generate());
        let now = Instant::now();
        add(&mut registry, A, profile, "t1", now);
        add(&mut registry, B, other, "t2", now);
        assert_eq!(
            registry.reconcile(profile, &listed(&[("t1", "s2")]), now),
            0
        );
        assert_eq!(registry.entries[A].space, "s2");
        assert_eq!(
            registry.reconcile(profile, &listed(&[("t9", "s1")]), now),
            1
        );
        assert!(!registry.entries.contains_key(A));
        // The list of one profile says nothing about another one's tab.
        assert!(registry.entries.contains_key(B));
    }

    #[test]
    fn a_tab_not_listed_yet_is_kept_for_a_moment() {
        let mut registry = Registry::default();
        let (profile, now) = (ProfileId::generate(), Instant::now());
        add(&mut registry, A, profile, "t1", now);
        assert_eq!(registry.reconcile(profile, &Vec::new(), now), 0);
        assert_eq!(
            registry.reconcile(profile, &Vec::new(), now + LIST_GRACE),
            1
        );
    }

    #[test]
    fn a_stop_while_a_tab_opens_keeps_it_from_the_app() {
        let mut registry = Registry::default();
        let (profile, now) = (ProfileId::generate(), Instant::now());
        let stops = registry.stops;
        assert_eq!(registry.forget_all(), 0);
        assert!(!registry.record(A, profile, "t1".to_owned(), "s1".to_owned(), stops, now));
        assert!(registry.entries.is_empty());
    }

    #[test]
    fn stop_all_forgets_every_agent_tab() {
        let now = Instant::now();
        {
            let mut registry = lock(&REGISTRY);
            let profile = ProfileId::generate();
            add(&mut registry, A, profile, "stop-all-1", now);
            add(&mut registry, B, profile, "stop-all-2", now);
        }
        super::super::stop_all_parts(
            &super::super::Switch::default(),
            &super::super::sessions::Sessions::default(),
            &Broker::new(),
        );
        let registry = lock(&REGISTRY);
        assert_eq!(registry.app_of("stop-all-1"), None);
        assert_eq!(registry.app_of("stop-all-2"), None);
    }

    #[tokio::test]
    async fn forgetting_the_tab_ends_a_running_call() {
        let mut registry = Registry::default();
        add(
            &mut registry,
            A,
            ProfileId::generate(),
            "t1",
            Instant::now(),
        );
        let held = registry.entries[A].held.subscribe();
        assert_eq!(until_dropped(held.clone(), async { Ok(7) }).await, Ok(7));
        assert!(registry.forget(A));
        let running = std::future::pending::<Result<(), ToolRefusal>>();
        assert_eq!(
            until_dropped(held, running).await,
            Err(ToolRefusal::NotFound)
        );
    }

    #[test]
    fn stop_denies_only_the_browse_requests_of_the_app() {
        let broker = Broker::new();
        let now = Instant::now();
        let ask = |app: &str, tool: &str| {
            let preview = Preview {
                label: "Do".to_owned(),
                rows: Vec::new(),
                body: None,
            };
            broker
                .request(app, tool, &json!({}), preview, now)
                .expect("queued")
        };
        let _waiting = [ask(A, "click"), ask(A, "send"), ask(B, "click")];
        let area = |tool: &str| match tool {
            "click" => Some(Area::Browse),
            _ => Some(Area::Mail),
        };
        assert_eq!(deny_browse(&broker, A, &area, now), 1);
        let left = broker.pending(now);
        assert_eq!(left.len(), 2);
        assert!(!left.iter().any(|r| r.app_id == A && r.tool == "click"));
    }
}
