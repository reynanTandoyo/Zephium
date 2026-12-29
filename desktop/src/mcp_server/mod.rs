//! Zephium as an MCP server for outside AI apps (T-989, T-1055, T-1056): the
//! private pipe listener, the bridge handshake, the open sessions, Stop all,
//! the private-window rule, and the tool catalog and call path (`catalog`,
//! `handler`). The design is in docs/fork-mcp-server.md. Windows only
//! (DEC-121): elsewhere the endpoint never binds and nothing listens.
//!
//! Diagnostics lines name outcomes only, never keys, ids, tool arguments,
//! text or URLs.

#[cfg(feature = "work-product")]
mod agent_tab;
pub(crate) mod approvals_ui;
pub(crate) mod bridge;
#[cfg(feature = "work-product")]
mod catalog;
pub(crate) mod commands;
mod credentials;
pub(crate) mod handler;
pub(crate) mod refused_window;
mod sessions;
mod setup_apps;
mod snippets;
pub(crate) mod tools;
#[cfg(feature = "work-product")]
mod undo;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::AppHandle;
use tokio::io::{AsyncBufRead, AsyncRead, AsyncWrite, BufReader};
use tokio::sync::watch;
use zephium_core::mcp_server::{McpActivity, McpApp};
use zephium_core::ports::store::Store as _;
use zephium_mcp::server::approvals::Broker;
use zephium_mcp::server::endpoint::{EndpointRefusal, PipeListener};
use zephium_mcp::server::handshake::{server_handshake, HandshakeRefusal};
use zephium_mcp::server::keys::AppKey;
use zephium_mcp::server::limits::{
    CappedLines, RateLimiter, MAX_SESSIONS_PER_APP, MAX_SESSIONS_TOTAL,
};
use zephium_mcp::server::policy::Area;
use zephium_mcp::server::rmcp::{Peer, RoleServer, ServerHandler, ServiceExt};
use zephium_store::SqliteStore;

use handler::Handler;
use sessions::{Sessions, Ticket};

/// The app setting that keeps AI access on across restarts. Off by default.
const ENABLED_KEY: &str = "mcp_server.enabled";
/// Pause after a failed accept before the next one.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(250);
/// A listener that just stopped may still hold the pipe name for a moment:
/// binding is tried this many times before `squatted` is final.
const BIND_ATTEMPTS: u32 = 10;
const BIND_RETRY: Duration = Duration::from_millis(100);

/// The switch and Stop all. Stop all leaves `stopped` set until the person
/// switches AI access on again.
#[derive(Default)]
struct Switch {
    enabled: AtomicBool,
    stopped: AtomicBool,
}

impl Switch {
    fn enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn set(&self, on: bool) {
        if on {
            self.stopped.store(false, Ordering::SeqCst);
        }
        self.enabled.store(on, Ordering::SeqCst);
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.enabled.store(false, Ordering::SeqCst);
    }
}

struct State {
    /// For the changed event; commands and sessions both send it.
    app: AppHandle,
    identity: String,
    store: Arc<SqliteStore>,
    switch: Switch,
    broker: Broker,
    rate: RateLimiter,
    /// The amount limit per app.
    amounts: zephium_mcp::server::limits::AmountLimiter,
    // Without the Ask tool layer no call gets this far.
    #[cfg(feature = "work-product")]
    in_flight: zephium_mcp::server::limits::InFlight,
    /// The tools the catalog runs on, built once.
    #[cfg(feature = "work-product")]
    tools: crate::assist_tools::Composite,
    sessions: Sessions,
    peers: Peers,
    /// The running listener: its generation and its stop signal.
    listener: Mutex<Option<(u64, watch::Sender<bool>)>>,
    generation: AtomicU64,
}

static STATE: OnceLock<State> = OnceLock::new();

#[derive(Default)]
struct PeersInner {
    next: u64,
    entries: HashMap<u64, (String, Peer<RoleServer>)>,
}

/// The MCP peers of the running sessions, so an app can be told that its
/// tool list changed.
#[derive(Default)]
struct Peers {
    inner: Mutex<PeersInner>,
}

/// One registered peer. Dropping it removes the peer.
struct PeerSlot<'a> {
    peers: &'a Peers,
    id: u64,
}

impl Drop for PeerSlot<'_> {
    fn drop(&mut self) {
        lock(&self.peers.inner).entries.remove(&self.id);
    }
}

impl Peers {
    fn add(&self, app_id: &str, peer: Peer<RoleServer>) -> PeerSlot<'_> {
        let mut inner = lock(&self.inner);
        inner.next += 1;
        let id = inner.next;
        inner.entries.insert(id, (app_id.to_owned(), peer));
        PeerSlot { peers: self, id }
    }

    fn of(&self, app_id: &str) -> Vec<Peer<RoleServer>> {
        lock(&self.inner)
            .entries
            .values()
            .filter(|(owner, _)| owner == app_id)
            .map(|(_, peer)| peer.clone())
            .collect()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn line(arguments: std::fmt::Arguments<'_>) {
    crate::write_diagnostic(arguments);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// Sets up the server once at startup and starts the listener when AI access
/// was left on.
pub(crate) fn install(app: &AppHandle, store: Arc<SqliteStore>) {
    let enabled = store.app_setting(ENABLED_KEY).as_deref() == Some("true");
    let identity = app.config().identifier.clone();
    let state = STATE.get_or_init(|| State {
        app: app.clone(),
        #[cfg(feature = "work-product")]
        tools: catalog::tools(app, Arc::clone(&store)),
        identity,
        store,
        switch: Switch::default(),
        broker: Broker::new(),
        rate: RateLimiter::new(),
        amounts: Default::default(),
        #[cfg(feature = "work-product")]
        in_flight: zephium_mcp::server::limits::InFlight::new(),
        sessions: Sessions::default(),
        peers: Peers::default(),
        listener: Mutex::new(None),
        generation: AtomicU64::new(0),
    });
    state.switch.set(enabled);
    if enabled {
        start_listener(state);
    }
}

/// Switches AI access on or off, saves the setting and starts or stops the
/// listener. Switching off also ends every session and denies every pending
/// approval. `false` when the setting could not be saved.
pub(crate) fn set_enabled(_app: &AppHandle, on: bool) -> bool {
    let Some(state) = STATE.get() else {
        return false;
    };
    let saved = state
        .store
        .set_app_setting(ENABLED_KEY.to_owned(), on.to_string());
    state.switch.set(on);
    if on {
        start_listener(state);
    } else {
        stop_listener(state);
        let (sessions, approvals) = end_everything(&state.sessions, &state.broker);
        line(format_args!(
            "mcp: switched_off sessions={sessions} approvals={approvals}"
        ));
        approvals_ui::emit();
    }
    saved
}

/// Stop all: switches AI access off, ends every session, denies every pending
/// approval and stops the listener. Returns the sessions and approvals ended.
pub(crate) fn stop_all(_app: &AppHandle) -> (usize, usize) {
    let Some(state) = STATE.get() else {
        return (0, 0);
    };
    let _ = state
        .store
        .set_app_setting(ENABLED_KEY.to_owned(), "false".to_owned());
    let (sessions, approvals) = stop_all_parts(&state.switch, &state.sessions, &state.broker);
    stop_listener(state);
    line(format_args!(
        "mcp: stop_all sessions={sessions} approvals={approvals}"
    ));
    approvals_ui::emit();
    (sessions, approvals)
}

/// A right of `app_id` changed: each of its open sessions is told to fetch
/// the tool list again, so the change shows before the next call. Returns how
/// many sessions were told.
pub(crate) fn notify_rights_changed(app_id: &str) -> usize {
    let Some(state) = STATE.get() else {
        return 0;
    };
    let peers = state.peers.of(app_id);
    let count = peers.len();
    if count > 0 {
        tauri::async_runtime::spawn(async move {
            for peer in peers {
                // A session that just closed cannot be told; nothing to do.
                let _ = peer.notify_tool_list_changed().await;
            }
        });
    }
    line(format_args!("mcp: tools_changed sessions={count}"));
    count
}

/// A private window came to the front: every session ends and every pending
/// approval is denied. The listener keeps running; new handshakes are refused
/// while the private window stays in front.
pub(crate) fn on_private_window_active() {
    let Some(state) = STATE.get() else {
        return;
    };
    let (sessions, approvals) = end_everything(&state.sessions, &state.broker);
    // The roster projection repeats while the private window is in front:
    // only a call that ended something is worth a line.
    if sessions > 0 || approvals > 0 {
        line(format_args!(
            "mcp: private_window ended sessions={sessions} approvals={approvals}"
        ));
        changed();
        approvals_ui::emit();
    }
}

/// Tells the settings screen that the state changed (a session came or went,
/// the listener started or stopped).
fn changed() {
    if let Some(state) = STATE.get() {
        commands::emit_changed(&state.app);
    }
}

/// Follows each sidebar projection, after `page_assist` did: which Space is in
/// front, and which agent tabs the person closed.
pub(crate) fn observe_items(state: &zephium_ipc::ItemsState) {
    #[cfg(feature = "work-product")]
    agent_tab::observe_items(state);
    #[cfg(not(feature = "work-product"))]
    let _ = state;
}

/// Ends the sessions and denies the approvals; the apps also lose their agent
/// tabs, which stay open for the person.
fn end_everything(sessions: &Sessions, broker: &Broker) -> (usize, usize) {
    let ended = (sessions.end_all(), broker.revoke_all());
    #[cfg(feature = "work-product")]
    agent_tab::forget_all();
    ended
}

fn stop_all_parts(switch: &Switch, sessions: &Sessions, broker: &Broker) -> (usize, usize) {
    // Off first, so no handshake that finishes now is admitted.
    switch.stop();
    end_everything(sessions, broker)
}

/// Whether a handshake may go on: the switch, Stop all, the private window,
/// then the session limits. First match wins.
pub(super) fn admit(
    enabled: bool,
    stopped: bool,
    private: bool,
    total: usize,
    per_app: usize,
) -> Result<(), HandshakeRefusal> {
    if !enabled || stopped {
        return Err(HandshakeRefusal::Off);
    }
    if private {
        return Err(HandshakeRefusal::PrivateWindow);
    }
    if total >= MAX_SESSIONS_TOTAL || per_app >= MAX_SESSIONS_PER_APP {
        return Err(HandshakeRefusal::Busy);
    }
    Ok(())
}

/// What a handshake looks at, apart from the server `State`, so tests can
/// give their own switch, sessions, app rows and keys.
struct Door<'a> {
    switch: &'a Switch,
    sessions: &'a Sessions,
    /// Whether a private window is in front.
    private: &'a (dyn Fn() -> bool + Sync),
    /// The app row; the outer `None` means the store could not be read.
    find: &'a (dyn Fn(&str) -> Option<Option<McpApp>> + Sync),
    /// The stored key of an app, if there is one.
    key: &'a (dyn Fn(&str) -> Option<AppKey> + Sync),
    /// Writes one diagnostics line.
    log: &'a (dyn Fn(&str) + Sync),
}

impl Door<'_> {
    fn admit(&self, app_id: Option<&str>) -> Result<(), HandshakeRefusal> {
        let (total, per_app) = self.sessions.counts(app_id);
        admit(
            self.switch.enabled(),
            self.switch.stopped(),
            (self.private)(),
            total,
            per_app,
        )
    }

    fn lookup(&self, app_id: &str) -> Result<(McpApp, AppKey), HandshakeRefusal> {
        // The per-app session limit needs the app id, which the first `admit`
        // has not seen.
        self.admit(Some(app_id))?;
        let app = match (self.find)(app_id) {
            Some(Some(app)) => app,
            Some(None) => return Err(HandshakeRefusal::UnknownApp),
            None => return Err(HandshakeRefusal::Busy),
        };
        let key = checked_key((self.key)(app_id), &app.key_check)?;
        Ok((app, key))
    }

    /// The server side of the handshake on one connection, with its one
    /// diagnostics line. The app that proved its key and the area it asked
    /// for, or the refusal.
    async fn handshake<R, W>(
        &self,
        reader: &mut R,
        writer: &mut W,
    ) -> Result<(McpApp, Option<Area>), HandshakeRefusal>
    where
        R: AsyncBufRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let mut found: Option<McpApp> = None;
        let handshake = server_handshake(
            reader,
            writer,
            || self.admit(None),
            |app_id| {
                let (app, key) = self.lookup(app_id)?;
                found = Some(app);
                Ok(key)
            },
        )
        .await;
        let kind = found.as_ref().map_or("unknown", |app| app.kind.as_str());
        let result = handshake
            .as_ref()
            .err()
            .map_or("ok", |refusal| refusal.code());
        (self.log)(&format!("mcp: handshake kind={kind} result={result}"));
        match (handshake, found) {
            (Ok((_, area)), Some(app)) => Ok((app, area)),
            (Err(refusal), _) => Err(refusal),
            (Ok(_), None) => Err(HandshakeRefusal::Malformed),
        }
    }
}

/// The stored key, if it is the one the app row was made with. A missing or
/// stale credential is an unknown app.
fn checked_key(key: Option<AppKey>, key_check: &str) -> Result<AppKey, HandshakeRefusal> {
    match key {
        Some(key) if key.check() == key_check => Ok(key),
        _ => Err(HandshakeRefusal::UnknownApp),
    }
}

async fn stop_requested(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

fn start_listener(state: &'static State) {
    let mut slot = lock(&state.listener);
    if slot.is_some() {
        return;
    }
    let generation = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let (stop, receiver) = watch::channel(false);
    *slot = Some((generation, stop));
    drop(slot);
    tauri::async_runtime::spawn(listen(state, generation, receiver));
}

fn stop_listener(state: &State) {
    if let Some((_, stop)) = lock(&state.listener).take() {
        let _ = stop.send(true);
    }
}

/// Clears the listener slot when it still belongs to `generation`.
fn forget_listener(state: &State, generation: u64) {
    let mut slot = lock(&state.listener);
    if slot.as_ref().is_some_and(|(owner, _)| *owner == generation) {
        *slot = None;
    }
}

async fn bind(
    state: &State,
    stop: &watch::Receiver<bool>,
) -> Result<PipeListener, EndpointRefusal> {
    let mut attempt = 1;
    loop {
        let bound = PipeListener::bind(&state.identity);
        let stopping = *stop.borrow();
        let squatted = matches!(bound, Err(EndpointRefusal::Squatted));
        if !squatted || attempt >= BIND_ATTEMPTS || stopping {
            return bound;
        }
        attempt += 1;
        tokio::time::sleep(BIND_RETRY).await;
    }
}

async fn listen(state: &'static State, generation: u64, mut stop: watch::Receiver<bool>) {
    let mut listener = match bind(state, &stop).await {
        Ok(listener) => listener,
        Err(refusal) => {
            line(format_args!("mcp: listener refused({})", refusal.code()));
            forget_listener(state, generation);
            return;
        }
    };
    if *stop.borrow() {
        line(format_args!("mcp: listener stopped"));
        return;
    }
    line(format_args!("mcp: listener started"));
    changed();
    loop {
        tokio::select! {
            () = stop_requested(&mut stop) => break,
            accepted = listener.accept() => match accepted {
                Ok(stream) => {
                    tauri::async_runtime::spawn(serve_connection(state, stream));
                }
                Err(EndpointRefusal::PeerMismatch) => {
                    line(format_args!("mcp: handshake kind=unknown result=peer_mismatch"));
                }
                Err(_) => tokio::time::sleep(ACCEPT_BACKOFF).await,
            },
        }
    }
    drop(listener);
    forget_listener(state, generation);
    line(format_args!("mcp: listener stopped"));
    changed();
}

fn record_connect(state: &State, app: &McpApp) {
    let at = now_ms();
    let _ = state.store.touch_mcp_app(app.profile, app.id.clone(), at);
    let _ = state.store.add_mcp_activity(McpActivity {
        id: 0,
        profile: app.profile,
        at,
        app_id: app.id.clone(),
        // The connection belongs to no area; the store takes codes only.
        area: "server".to_owned(),
        tool: "connect".to_owned(),
        risk: "transport".to_owned(),
        result: "ok".to_owned(),
        duration_ms: 0,
        undo: None,
    });
}

/// One accepted connection: the handshake, then MCP until the app leaves or
/// the session is ended.
async fn serve_connection<S>(state: &'static State, stream: S)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (reader, mut writer) = tokio::io::split(stream);
    // The same buffered reader carries on after the handshake, so no MCP
    // bytes that arrived with the last handshake line are lost.
    let mut reader = BufReader::new(reader);
    let find = |app_id: &str| state.store.find_mcp_app(app_id.to_owned());
    let key = |app_id: &str| credentials::read_key(&state.identity, app_id);
    let log = |text: &str| line(format_args!("{text}"));
    let door = Door {
        switch: &state.switch,
        sessions: &state.sessions,
        private: &crate::private_window::private_in_front,
        find: &find,
        key: &key,
        log: &log,
    };
    let Ok((app, area)) = door.handshake(&mut reader, &mut writer).await else {
        return;
    };
    let kind = app.kind.as_str();
    let mut ticket: Ticket<'static> = match state.sessions.register(&app.id) {
        Ok(ticket) => ticket,
        Err(refusal) => {
            line(format_args!(
                "mcp: session kind={kind} result={}",
                refusal.code()
            ));
            return;
        }
    };
    record_connect(state, &app);
    changed();
    let handler = Handler {
        area,
        #[cfg(feature = "work-product")]
        app_id: app.id.clone(),
        #[cfg(feature = "work-product")]
        profile: app.profile,
    };
    run_session(handler, reader, writer, &mut ticket, &state.peers, &app.id).await;
    drop(ticket);
    line(format_args!("mcp: session kind={kind} result=closed"));
    changed();
}

/// Serves MCP to `handler` over the stream of a session that passed the
/// handshake, until the app leaves or the session is ended. The line cap is
/// on the reading side. Ending the session closes the stream.
async fn run_session<H, R, W>(
    handler: H,
    reader: R,
    writer: W,
    ticket: &mut Ticket<'_>,
    peers: &Peers,
    app_id: &str,
) where
    H: ServerHandler + ServiceExt<RoleServer>,
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let transport = (CappedLines::new(reader), writer);
    let running = tokio::select! {
        served = ServiceExt::<RoleServer>::serve(handler, transport) => served.ok(),
        () = ticket.ended() => None,
    };
    if let Some(running) = running {
        let _peer = peers.add(app_id, running.peer().clone());
        // Dropping the running service cancels it and closes the pipe.
        tokio::select! {
            _ = running.waiting() => {}
            () = ticket.ended() => {}
        }
    }
}

#[cfg(test)]
mod tests;
