//! The Tauri commands and the event behind the "AI apps" settings screen
//! (T-1061). Every command is for the main window only and refuses in a
//! private window. None of them returns, logs or stores the app key: it goes
//! from `AppKey::generate` into the credential store and nowhere else.
//!
//! Diagnostics lines name outcomes only, never ids, labels or keys.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, WebviewWindow};
use zephium_core::ids::ProfileId;
#[cfg(feature = "work-product")]
use zephium_core::mcp_server::MAX_MCP_ACTIVITY_PER_PROFILE;
use zephium_core::mcp_server::{McpActivity, McpApp, McpAppKind, McpPast, McpRight};
use zephium_core::ports::store::Store as _;
use zephium_ipc::{
    McpServerActivityV1, McpServerAgentTabV1, McpServerAppKindV1, McpServerAppV1,
    McpServerApprovalV1, McpServerAreaV1, McpServerConnectV1, McpServerDecisionV1,
    McpServerErrorV1, McpServerPastV1, McpServerRightV1, McpServerRightsV1, McpServerSnippetV1,
    McpServerStateV1,
};
use zephium_mcp::server::keys::{app_id_ok, new_app_id, AppKey};
use zephium_mcp::server::limits::MAX_APPS_PER_PROFILE;
use zephium_mcp::server::policy::Area;

#[cfg(feature = "work-product")]
use super::{agent_tab, undo};
use super::{approvals_ui, credentials, line, lock, now_ms, setup_apps, snippets, State, STATE};
use crate::{authorize, shutdown_started, CallerPolicy, Handle, MAIN_LABEL};

const EVENT: &str = "zephium:mcp-server-changed";
/// The most activity rows one call returns.
const MAX_ACTIVITY_LIMIT: u32 = 200;
/// How long a command waits for the window's profile.
const PROFILE_WAIT: Duration = Duration::from_secs(2);
/// What the activity list shows for an app that was removed.
const REMOVED_APP_LABEL: &str = "-";
/// The area of rows that belong to no area: connecting and disconnecting.
const SERVER_AREA: &str = "server";
const TRANSPORT_RISK: &str = "transport";

/// The AI access state changed; read it again.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:mcp-server-changed")]
pub(crate) struct McpServerChanged(McpServerStateV1);

#[cfg(feature = "work-product")]
pub(super) const AGENT_TABS_EVENT: &str = "zephium:mcp-server-agent-tabs";

/// The agent tabs changed; this is the whole list.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:mcp-server-agent-tabs")]
pub(crate) struct McpServerAgentTabs(pub(super) Vec<McpServerAgentTabV1>);

// ---- pure helpers ----

fn right_to_ipc(right: McpRight) -> McpServerRightV1 {
    match right {
        McpRight::Off => McpServerRightV1::Off,
        McpRight::Read => McpServerRightV1::Read,
        McpRight::Change => McpServerRightV1::Change,
    }
}

fn right_from_ipc(right: &McpServerRightV1) -> McpRight {
    match right {
        McpServerRightV1::Off => McpRight::Off,
        McpServerRightV1::Read => McpRight::Read,
        McpServerRightV1::Change => McpRight::Change,
    }
}

fn past_to_ipc(past: McpPast) -> McpServerPastV1 {
    match past {
        McpPast::Off => McpServerPastV1::Off,
        McpPast::Ask => McpServerPastV1::Ask,
        McpPast::Allowed => McpServerPastV1::Allowed,
    }
}

fn past_from_ipc(past: &McpServerPastV1) -> McpPast {
    match past {
        McpServerPastV1::Off => McpPast::Off,
        McpServerPastV1::Ask => McpPast::Ask,
        McpServerPastV1::Allowed => McpPast::Allowed,
    }
}

fn kind_to_ipc(kind: McpAppKind) -> McpServerAppKindV1 {
    match kind {
        McpAppKind::ClaudeCode => McpServerAppKindV1::ClaudeCode,
        McpAppKind::ClaudeDesktop => McpServerAppKindV1::ClaudeDesktop,
        McpAppKind::Antigravity => McpServerAppKindV1::Antigravity,
        McpAppKind::Other => McpServerAppKindV1::Other,
    }
}

fn kind_from_ipc(kind: &McpServerAppKindV1) -> McpAppKind {
    match kind {
        McpServerAppKindV1::ClaudeCode => McpAppKind::ClaudeCode,
        McpServerAppKindV1::ClaudeDesktop => McpAppKind::ClaudeDesktop,
        McpServerAppKindV1::Antigravity => McpAppKind::Antigravity,
        McpServerAppKindV1::Other => McpAppKind::Other,
    }
}

/// The areas a setup is written for: those the person picked whose right is
/// not Off, in a fixed order. None of them gives the one connection `zephium`.
fn offered_areas(app: &McpApp, picked: &[McpServerAreaV1]) -> Vec<Area> {
    [
        (McpServerAreaV1::Mail, app.mail, Area::Mail),
        (McpServerAreaV1::Calendar, app.calendar, Area::Calendar),
        (McpServerAreaV1::Browse, app.browse, Area::Browse),
    ]
    .into_iter()
    .filter(|(name, right, _)| *right != McpRight::Off && picked.contains(name))
    .map(|(_, _, area)| area)
    .collect()
}

/// The state shown while nothing can be read or the window is private.
fn closed_state() -> McpServerStateV1 {
    McpServerStateV1 {
        enabled: false,
        running: false,
        apps: Vec::new(),
        live_sessions: 0,
        pending_approvals: 0,
    }
}

/// One app row for the screen. It carries no key and no key check.
fn app_view(app: &McpApp, live: bool) -> McpServerAppV1 {
    McpServerAppV1 {
        id: app.id.clone(),
        kind: kind_to_ipc(app.kind),
        label: app.label.clone(),
        mail: right_to_ipc(app.mail),
        calendar: right_to_ipc(app.calendar),
        browse: right_to_ipc(app.browse),
        past: past_to_ipc(app.past),
        created_at: app.created_at.to_string(),
        last_used_at: app.last_used_at.map(|at| at.to_string()),
        live,
    }
}

/// One activity row for the screen: the app's label, or `-` when the app was
/// removed since.
fn activity_view(row: &McpActivity, labels: &HashMap<String, String>) -> McpServerActivityV1 {
    McpServerActivityV1 {
        id: row.id.to_string(),
        at: row.at.to_string(),
        app_label: labels
            .get(&row.app_id)
            .cloned()
            .unwrap_or_else(|| REMOVED_APP_LABEL.to_owned()),
        area: row.area.clone(),
        tool: row.tool.clone(),
        risk: row.risk.clone(),
        result: row.result.clone(),
        can_undo: row.undo.is_some(),
    }
}

fn clamp_limit(limit: u32) -> usize {
    usize::try_from(limit.clamp(1, MAX_ACTIVITY_LIMIT)).unwrap_or(1)
}

/// Connect is refused for a bad label (`Invalid`) and for a full profile
/// (`Capacity`), in that order.
fn check_connect(request: &McpServerConnectV1, existing: usize) -> Result<(), McpServerErrorV1> {
    if !request.validate() {
        return Err(McpServerErrorV1::Invalid);
    }
    if existing >= MAX_APPS_PER_PROFILE {
        return Err(McpServerErrorV1::Capacity);
    }
    Ok(())
}

fn activity_row(profile: ProfileId, app_id: &str, tool: &str) -> McpActivity {
    McpActivity {
        id: 0,
        profile,
        at: now_ms(),
        app_id: app_id.to_owned(),
        area: SERVER_AREA.to_owned(),
        tool: tool.to_owned(),
        risk: TRANSPORT_RISK.to_owned(),
        result: "ok".to_owned(),
        duration_ms: 0,
        undo: None,
    }
}

// ---- state and the window's profile ----

/// The profile the main window shows. The roster answers through the actor,
/// so it is awaited off the async threads.
async fn current_profile(app: &AppHandle) -> Option<ProfileId> {
    let receiver = app.try_state::<Handle>()?.profiles();
    let view = tokio::task::spawn_blocking(move || receiver.recv_timeout(PROFILE_WAIT))
        .await
        .ok()?
        .ok()??;
    let id = view.current?;
    ProfileId::parse(&id).filter(|profile| profile.to_string() == id)
}

/// The state of `profile`; `None` when the store cannot be read.
fn build_state(state: &State, profile: ProfileId) -> Option<McpServerStateV1> {
    let apps = state.store.list_mcp_apps(profile)?;
    let (live_sessions, _) = state.sessions.counts(None);
    let pending = state.broker.pending(Instant::now()).len();
    Some(McpServerStateV1 {
        enabled: state.switch.enabled(),
        running: lock(&state.listener).is_some(),
        apps: apps
            .iter()
            .map(|app| app_view(app, state.sessions.counts(Some(&app.id)).1 > 0))
            .collect(),
        live_sessions: u32::try_from(live_sessions).unwrap_or(u32::MAX),
        pending_approvals: u32::try_from(pending).unwrap_or(u32::MAX),
    })
}

/// What a command needs once its checks pass.
struct Admitted {
    state: &'static State,
    profile: ProfileId,
}

/// The checks every command starts with: main window, no shutdown, no private
/// window in front, the server installed and the window's profile known.
async fn admit(
    caller: &WebviewWindow,
    app: &AppHandle,
    name: &'static str,
) -> Result<Admitted, McpServerErrorV1> {
    if !authorize(caller, CallerPolicy::Main, name) || shutdown_started(app) {
        return Err(McpServerErrorV1::Unavailable);
    }
    if crate::private_window::private_in_front() {
        return Err(McpServerErrorV1::Private);
    }
    let state = STATE.get().ok_or(McpServerErrorV1::Unavailable)?;
    let profile = current_profile(app)
        .await
        .ok_or(McpServerErrorV1::Unavailable)?;
    Ok(Admitted { state, profile })
}

/// The state for the screen: closed when the window is private or the profile
/// or the store cannot be read.
async fn view(app: &AppHandle) -> McpServerStateV1 {
    if crate::private_window::private_in_front() {
        return closed_state();
    }
    let Some(state) = STATE.get() else {
        return closed_state();
    };
    let Some(profile) = current_profile(app).await else {
        return closed_state();
    };
    build_state(state, profile).unwrap_or_else(closed_state)
}

/// Tells the main window that something changed. It is queued, so it is safe
/// to call from the actor's thread, a session task or a command.
pub(crate) fn emit_changed(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = view(&app).await;
        emit_state(&app, state);
    });
}

fn emit_state(app: &AppHandle, state: McpServerStateV1) {
    crate::emit_to_privileged(app, MAIN_LABEL, EVENT, &McpServerChanged(state));
}

/// The state for a command's answer, also sent to the window as the event.
async fn answer(app: &AppHandle) -> McpServerStateV1 {
    let state = view(app).await;
    emit_state(app, state.clone());
    state
}

// ---- the work, on a blocking thread ----

/// A blocking store or credential call is made off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, McpServerErrorV1> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| McpServerErrorV1::Unavailable)
}

/// The app `app_id` of `profile`. Another profile's app is not found.
fn find_app(state: &State, profile: ProfileId, app_id: &str) -> Result<McpApp, McpServerErrorV1> {
    if !app_id_ok(app_id) {
        return Err(McpServerErrorV1::Invalid);
    }
    match state.store.find_mcp_app(app_id.to_owned()) {
        Some(Some(app)) if app.profile == profile => Ok(app),
        Some(_) => Err(McpServerErrorV1::NotFound),
        None => Err(McpServerErrorV1::Unavailable),
    }
}

fn connect_now(
    state: &State,
    profile: ProfileId,
    request: &McpServerConnectV1,
    exe: &Path,
) -> Result<McpServerSnippetV1, McpServerErrorV1> {
    let existing = state
        .store
        .list_mcp_apps(profile)
        .ok_or(McpServerErrorV1::Unavailable)?;
    check_connect(request, existing.len())?;
    let app_id = new_app_id().ok_or(McpServerErrorV1::Unavailable)?;
    let key = AppKey::generate().ok_or(McpServerErrorV1::Unavailable)?;
    if !credentials::write_key(&state.identity, &app_id, &key) {
        line(format_args!("mcp: connect_app result=key_not_stored"));
        return Err(McpServerErrorV1::Unavailable);
    }
    let row = McpApp {
        id: app_id.clone(),
        profile,
        kind: kind_from_ipc(&request.kind),
        label: request.label.clone(),
        key_check: key.check(),
        mail: McpRight::Off,
        calendar: McpRight::Off,
        browse: McpRight::Off,
        past: McpPast::Ask,
        created_at: now_ms(),
        last_used_at: None,
    };
    let refused = match state.store.put_mcp_app(row) {
        Some(true) => None,
        Some(false) => Some(McpServerErrorV1::Capacity),
        None => Some(McpServerErrorV1::Unavailable),
    };
    if let Some(refused) = refused {
        // No row, so no use for the key.
        let _ = credentials::delete_key(&state.identity, &app_id);
        line(format_args!("mcp: connect_app result=not_stored"));
        return Err(refused);
    }
    let _ = state
        .store
        .add_mcp_activity(activity_row(profile, &app_id, "connect_app"));
    line(format_args!(
        "mcp: connect_app kind={} result=ok",
        kind_from_ipc(&request.kind).as_str()
    ));
    Ok(snippets::snippet(
        request.kind.clone(),
        &state.identity,
        &app_id,
        exe,
        &[],
    ))
}

/// Removes the app and its key; returns the kind it was, so the caller can
/// take Zephium out of that AI app's own list.
fn disconnect_now(
    state: &State,
    profile: ProfileId,
    app_id: &str,
) -> Result<McpAppKind, McpServerErrorV1> {
    let app = find_app(state, profile, app_id)?;
    let sessions = state.sessions.end_app(&app.id);
    let approvals = state.broker.revoke_app(&app.id);
    #[cfg(feature = "work-product")]
    agent_tab::forget(&app.id);
    approvals_ui::emit();
    let key_deleted = credentials::delete_key(&state.identity, &app.id);
    match state.store.remove_mcp_app(profile, app.id.clone()) {
        Some(true) => {}
        Some(false) => return Err(McpServerErrorV1::NotFound),
        None => return Err(McpServerErrorV1::Unavailable),
    }
    let _ = state
        .store
        .add_mcp_activity(activity_row(profile, &app.id, "disconnect_app"));
    state.rate.forget(&app.id);
    state.amounts.forget(&app.id);
    line(format_args!(
        "mcp: disconnect_app kind={} sessions={sessions} approvals={approvals} key_deleted={key_deleted}",
        app.kind.as_str()
    ));
    Ok(app.kind)
}

fn set_rights_now(
    state: &State,
    profile: ProfileId,
    request: &McpServerRightsV1,
) -> Result<(), McpServerErrorV1> {
    if !request.validate() {
        return Err(McpServerErrorV1::Invalid);
    }
    find_app(state, profile, &request.app_id)?;
    match state.store.set_mcp_app_rights(
        profile,
        request.app_id.clone(),
        right_from_ipc(&request.mail),
        right_from_ipc(&request.calendar),
        right_from_ipc(&request.browse),
    ) {
        Some(true) => {}
        Some(false) => return Err(McpServerErrorV1::NotFound),
        None => return Err(McpServerErrorV1::Unavailable),
    }
    match state.store.set_mcp_app_past(
        profile,
        request.app_id.clone(),
        past_from_ipc(&request.past),
    ) {
        Some(true) => {}
        Some(false) => return Err(McpServerErrorV1::NotFound),
        None => return Err(McpServerErrorV1::Unavailable),
    }
    super::notify_rights_changed(&request.app_id);
    line(format_args!("mcp: set_rights result=ok"));
    Ok(())
}

fn activity_now(state: &State, profile: ProfileId, limit: u32) -> Vec<McpServerActivityV1> {
    let labels: HashMap<String, String> = state
        .store
        .list_mcp_apps(profile)
        .unwrap_or_default()
        .into_iter()
        .map(|app| (app.id, app.label))
        .collect();
    state
        .store
        .list_mcp_activity(profile, clamp_limit(limit))
        .unwrap_or_default()
        .iter()
        .map(|row| activity_view(row, &labels))
        .collect()
}

// ---- the commands ----

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_state(caller: WebviewWindow, app: AppHandle) -> McpServerStateV1 {
    if !authorize(&caller, CallerPolicy::Main, "mcp_server_state") || shutdown_started(&app) {
        return closed_state();
    }
    view(&app).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_set_enabled(
    caller: WebviewWindow,
    app: AppHandle,
    enabled: bool,
) -> McpServerStateV1 {
    if !authorize(&caller, CallerPolicy::Main, "mcp_server_set_enabled")
        || shutdown_started(&app)
        || crate::private_window::private_in_front()
    {
        return view(&app).await;
    }
    let handle = app.clone();
    let saved = blocking(move || super::set_enabled(&handle, enabled))
        .await
        .unwrap_or(false);
    if !saved {
        line(format_args!("mcp: set_enabled result=not_saved"));
    }
    answer(&app).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_connect(
    caller: WebviewWindow,
    app: AppHandle,
    request: McpServerConnectV1,
) -> Result<McpServerSnippetV1, McpServerErrorV1> {
    let admitted = admit(&caller, &app, "mcp_server_connect").await?;
    let exe = std::env::current_exe().map_err(|_| McpServerErrorV1::Unavailable)?;
    let snippet =
        blocking(move || connect_now(admitted.state, admitted.profile, &request, &exe)).await??;
    answer(&app).await;
    Ok(snippet)
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_snippet(
    caller: WebviewWindow,
    app: AppHandle,
    app_id: String,
    areas: Vec<McpServerAreaV1>,
) -> Result<McpServerSnippetV1, McpServerErrorV1> {
    let admitted = admit(&caller, &app, "mcp_server_snippet").await?;
    let exe = std::env::current_exe().map_err(|_| McpServerErrorV1::Unavailable)?;
    blocking(move || -> Result<McpServerSnippetV1, McpServerErrorV1> {
        let row = find_app(admitted.state, admitted.profile, &app_id)?;
        Ok(snippets::snippet(
            kind_to_ipc(row.kind),
            &admitted.state.identity,
            &row.id,
            &exe,
            &offered_areas(&row, &areas),
        ))
    })
    .await?
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_set_rights(
    caller: WebviewWindow,
    app: AppHandle,
    request: McpServerRightsV1,
) -> Result<McpServerStateV1, McpServerErrorV1> {
    let admitted = admit(&caller, &app, "mcp_server_set_rights").await?;
    blocking(move || set_rights_now(admitted.state, admitted.profile, &request)).await??;
    Ok(answer(&app).await)
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_disconnect(
    caller: WebviewWindow,
    app: AppHandle,
    app_id: String,
) -> Result<McpServerStateV1, McpServerErrorV1> {
    let admitted = admit(&caller, &app, "mcp_server_disconnect").await?;
    let kind =
        blocking(move || disconnect_now(admitted.state, admitted.profile, &app_id)).await??;
    // Best effort and in the background: it never delays or fails the disconnect.
    setup_apps::remove_in_background(kind);
    Ok(answer(&app).await)
}

/// "Set up for me": opens a visible terminal that runs the AI app's own
/// `mcp add` command for this connected app. `Invalid` for a kind without a
/// command, `Unavailable` when the AI app is not installed.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_set_up(
    caller: WebviewWindow,
    app: AppHandle,
    app_id: String,
    areas: Vec<McpServerAreaV1>,
) -> Result<(), McpServerErrorV1> {
    let admitted = admit(&caller, &app, "mcp_server_set_up").await?;
    let exe = std::env::current_exe().map_err(|_| McpServerErrorV1::Unavailable)?;
    let row = blocking(move || find_app(admitted.state, admitted.profile, &app_id)).await??;
    let areas = offered_areas(&row, &areas);
    setup_apps::set_up(row.kind, &exe, &admitted.state.identity, &row.id, &areas)
        .await
        .map_err(|fault| match fault {
            setup_apps::SetupFault::Invalid => McpServerErrorV1::Invalid,
            setup_apps::SetupFault::Unavailable => McpServerErrorV1::Unavailable,
        })
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_activity(
    caller: WebviewWindow,
    app: AppHandle,
    limit: u32,
) -> Vec<McpServerActivityV1> {
    let Ok(admitted) = admit(&caller, &app, "mcp_server_activity").await else {
        return Vec::new();
    };
    blocking(move || activity_now(admitted.state, admitted.profile, limit))
        .await
        .unwrap_or_default()
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_clear_activity(caller: WebviewWindow, app: AppHandle) -> bool {
    let Ok(admitted) = admit(&caller, &app, "mcp_server_clear_activity").await else {
        return false;
    };
    blocking(move || {
        admitted
            .state
            .store
            .clear_mcp_activity(admitted.profile)
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false)
}

/// Puts back what the call of activity row `id` changed, once. `false` when
/// there was nothing to undo or it did not work.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_undo(caller: WebviewWindow, app: AppHandle, id: String) -> bool {
    // A private window is refused here, before the Undo is taken.
    let Ok(admitted) = admit(&caller, &app, "mcp_server_undo").await else {
        return false;
    };
    let done = undo_now(&app, admitted, &id).await;
    line(format_args!(
        "mcp: undo result={}",
        if done { "ok" } else { "failed" }
    ));
    answer(&app).await;
    done
}

#[cfg(feature = "work-product")]
async fn undo_now(app: &AppHandle, admitted: Admitted, id: &str) -> bool {
    let Admitted { state, profile } = admitted;
    let Ok(id) = id.parse::<i64>() else {
        return false;
    };
    let claimed = blocking(move || {
        let rows = state
            .store
            .list_mcp_activity(profile, MAX_MCP_ACTIVITY_PER_PROFILE)?;
        undo::claim(id, &rows, |id| state.store.take_mcp_undo(profile, id))
    })
    .await;
    let Ok(Some((row, op))) = claimed else {
        return false;
    };
    let started = Instant::now();
    let done = undo::apply(app, row.profile, &op).await;
    let entry = McpActivity {
        id: 0,
        at: now_ms(),
        tool: "undo".to_owned(),
        result: if done { "ok" } else { "failed" }.to_owned(),
        duration_ms: i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX),
        undo: None,
        ..row
    };
    let _ = blocking(move || state.store.add_mcp_activity(entry)).await;
    done
}

/// Without the Ask tool layer no call leaves an Undo.
#[cfg(not(feature = "work-product"))]
async fn undo_now(_app: &AppHandle, _admitted: Admitted, _id: &str) -> bool {
    false
}

/// The cards waiting for the person; none in a private window. The card itself
/// floats over the page in the float window, so that window may ask, answer
/// and stop all as well (DEC-119).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_approvals(
    caller: WebviewWindow,
    app: AppHandle,
) -> Vec<McpServerApprovalV1> {
    if !authorize(&caller, CallerPolicy::MainOrFloat, "mcp_server_approvals")
        || shutdown_started(&app)
        || crate::private_window::private_in_front()
    {
        return Vec::new();
    }
    blocking(|| approvals_ui::views(Instant::now()))
        .await
        .unwrap_or_default()
}

/// The person's answer to one card. `false` when it did not count.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_decide(
    caller: WebviewWindow,
    app: AppHandle,
    decision: McpServerDecisionV1,
) -> bool {
    if !authorize(&caller, CallerPolicy::MainOrFloat, "mcp_server_decide") || shutdown_started(&app)
    {
        return false;
    }
    let Some(state) = STATE.get() else {
        return false;
    };
    let private = crate::private_window::private_in_front();
    let counted = approvals_ui::decide(&state.broker, &decision, private, Instant::now());
    if counted {
        approvals_ui::emit();
    }
    counted
}

/// The tabs outside AI apps work in, for the tab badge; none in a private
/// window.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_agent_tabs(
    caller: WebviewWindow,
    app: AppHandle,
) -> Vec<McpServerAgentTabV1> {
    if !authorize(&caller, CallerPolicy::Main, "mcp_server_agent_tabs")
        || shutdown_started(&app)
        || crate::private_window::private_in_front()
    {
        return Vec::new();
    }
    #[cfg(feature = "work-product")]
    let tabs = blocking(agent_tab::views).await.unwrap_or_default();
    #[cfg(not(feature = "work-product"))]
    let tabs = Vec::new();
    tabs
}

/// The Stop button of an agent tab. The tab stays open; `false` when no app
/// holds it. Stopping is always safe, so it works in a private window too.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_stop_agent_tab(
    caller: WebviewWindow,
    app: AppHandle,
    tab: String,
) -> bool {
    if !authorize(&caller, CallerPolicy::Main, "mcp_server_stop_agent_tab")
        || shutdown_started(&app)
    {
        return false;
    }
    #[cfg(feature = "work-product")]
    let stopped = agent_tab::stop(&tab);
    #[cfg(not(feature = "work-product"))]
    let stopped = {
        let _ = tab;
        false
    };
    stopped
}

/// Stop all works in a private window too: ending everything is always safe.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mcp_server_stop_all(caller: WebviewWindow, app: AppHandle) -> McpServerStateV1 {
    if !authorize(&caller, CallerPolicy::MainOrFloat, "mcp_server_stop_all")
        || shutdown_started(&app)
    {
        return closed_state();
    }
    let handle = app.clone();
    let _ = blocking(move || super::stop_all(&handle)).await;
    answer(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connect(label: &str) -> McpServerConnectV1 {
        McpServerConnectV1 {
            kind: McpServerAppKindV1::ClaudeCode,
            label: label.to_owned(),
        }
    }

    fn app(kind: McpAppKind, key_check: &str) -> McpApp {
        McpApp {
            id: "0123456789abcdef01234567".to_owned(),
            profile: ProfileId::generate(),
            kind,
            label: "Claude Code".to_owned(),
            key_check: key_check.to_owned(),
            mail: McpRight::Read,
            calendar: McpRight::Off,
            browse: McpRight::Change,
            past: McpPast::Ask,
            created_at: 1_700_000_000_000,
            last_used_at: Some(1_700_000_001_000),
        }
    }

    #[test]
    fn connect_refuses_a_label_with_a_newline_as_invalid() {
        assert_eq!(
            check_connect(&connect("bad\nlabel"), 0),
            Err(McpServerErrorV1::Invalid)
        );
        assert_eq!(
            check_connect(&connect(""), 0),
            Err(McpServerErrorV1::Invalid)
        );
        // A bad label is reported before a full profile.
        assert_eq!(
            check_connect(&connect("bad\nlabel"), MAX_APPS_PER_PROFILE),
            Err(McpServerErrorV1::Invalid)
        );
        assert_eq!(check_connect(&connect("Claude Code"), 0), Ok(()));
    }

    #[test]
    fn connect_refuses_the_eleventh_app_as_capacity() {
        assert_eq!(MAX_APPS_PER_PROFILE, 10);
        assert_eq!(check_connect(&connect("Tenth"), 9), Ok(()));
        assert_eq!(
            check_connect(&connect("Eleventh"), 10),
            Err(McpServerErrorV1::Capacity)
        );
    }

    #[test]
    fn activity_limit_is_one_to_two_hundred() {
        assert_eq!(clamp_limit(0), 1);
        assert_eq!(clamp_limit(1), 1);
        assert_eq!(clamp_limit(50), 50);
        assert_eq!(clamp_limit(200), 200);
        assert_eq!(clamp_limit(201), 200);
        assert_eq!(clamp_limit(u32::MAX), 200);
    }

    #[test]
    fn activity_rows_name_the_app_or_a_dash_and_tell_if_undoable() {
        let labels: HashMap<String, String> = [(
            "0123456789abcdef01234567".to_owned(),
            "Claude Code".to_owned(),
        )]
        .into();
        let mut row = activity_row(ProfileId::generate(), "0123456789abcdef01234567", "x");
        row.id = 7;
        row.at = 1_700_000_000_000;
        let known = activity_view(&row, &labels);
        assert_eq!(known.app_label, "Claude Code");
        assert_eq!(
            (known.id.as_str(), known.at.as_str()),
            ("7", "1700000000000")
        );
        assert!(!known.can_undo);
        row.undo = Some("op".to_owned());
        row.app_id = "fedcba987654321012345678".to_owned();
        let gone = activity_view(&row, &labels);
        assert_eq!(gone.app_label, "-");
        assert!(gone.can_undo);
    }

    #[test]
    fn app_view_maps_rights_kind_and_times() {
        let view = app_view(&app(McpAppKind::Antigravity, "0123456789abcdef"), true);
        assert_eq!(view.kind, McpServerAppKindV1::Antigravity);
        assert_eq!(view.mail, McpServerRightV1::Read);
        assert_eq!(view.calendar, McpServerRightV1::Off);
        assert_eq!(view.browse, McpServerRightV1::Change);
        assert_eq!(view.past, McpServerPastV1::Ask);
        assert_eq!(view.created_at, "1700000000000");
        assert_eq!(view.last_used_at.as_deref(), Some("1700000001000"));
        assert!(view.live);
    }

    #[test]
    fn an_area_that_is_off_is_not_offered() {
        // The calendar is Off, mail and the browser are not.
        let row = app(McpAppKind::ClaudeCode, "0123456789abcdef");
        let all = [
            McpServerAreaV1::Browse,
            McpServerAreaV1::Mail,
            McpServerAreaV1::Calendar,
        ];
        assert_eq!(offered_areas(&row, &all), [Area::Mail, Area::Browse]);
        assert_eq!(offered_areas(&row, &[McpServerAreaV1::Calendar]), []);
        assert_eq!(offered_areas(&row, &[]), []);
    }

    #[test]
    fn kinds_and_rights_round_trip() {
        for kind in [
            McpAppKind::ClaudeCode,
            McpAppKind::ClaudeDesktop,
            McpAppKind::Antigravity,
            McpAppKind::Other,
        ] {
            assert_eq!(kind_from_ipc(&kind_to_ipc(kind)), kind);
        }
        for right in [McpRight::Off, McpRight::Read, McpRight::Change] {
            assert_eq!(right_from_ipc(&right_to_ipc(right)), right);
        }
    }

    #[test]
    fn closed_state_shows_nothing() {
        let closed = closed_state();
        assert!(!closed.enabled && !closed.running && closed.apps.is_empty());
        assert_eq!((closed.live_sessions, closed.pending_approvals), (0, 0));
    }

    #[test]
    fn nothing_the_commands_produce_holds_the_key() {
        let key = AppKey::generate().expect("random");
        let hex = key.to_hex();
        let check = key.check();
        let row = app(McpAppKind::ClaudeCode, &check);
        let state = McpServerStateV1 {
            enabled: true,
            running: true,
            apps: vec![app_view(&row, false)],
            live_sessions: 0,
            pending_approvals: 0,
        };
        let snippet = snippets::snippet(
            McpServerAppKindV1::ClaudeCode,
            "app.zephium.custom",
            &row.id,
            Path::new(r"C:\Program Files\Zephium\zephium.exe"),
            &[],
        );
        let event = McpServerChanged(state.clone());
        let json = serde_json::to_string(&(&state, &snippet)).expect("json");
        for text in [
            format!("{state:?}"),
            format!("{snippet:?}"),
            format!("{event:?}"),
            format!("{key:?}"),
            json,
        ] {
            assert!(!text.contains(&hex), "the key is in {text}");
            assert!(!text.contains(&check), "the key check is in {text}");
        }
    }
}
