//! The float card (T-1114): a small card, first the QR code, that floats in a
//! native window of its own over the visible web page. Web pages are native
//! views above the frame, so the frame cannot draw over one; this window can.
//!
//! This module holds the window's label and event, the typed request the
//! frame sends and Rust re-checks, the small state model that keeps one card
//! current and ignores answers about a card that has been replaced, and the
//! window itself with its four commands. Where the card goes is `geometry`;
//! the macOS window adapter is `macos`.
//!
//! One window exists, built on first use, hidden when no card is up and
//! reused for every card. `float_card_open` (main window) names a card and
//! where it floats; the float page measures its card and answers with
//! `float_card_layout`, and only that answer places and shows the window, so
//! the card never appears at a guessed size. A card that gets no answer in
//! [`LAYOUT_TIMEOUT`] is dropped. Everything that can take the card away
//! (Escape, losing focus, the main window moving or minimising, a tab switch,
//! a browser dialog, another card) ends in [`close`], which hides the window
//! and tells the page to drop its content.

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{Manager, State, Url, WebviewWindow};
use zephium_app::Handle;

use crate::{
    authorize, shutdown_started, CallerPolicy, MAIN_LABEL, MAX_NAVIGATION_INPUT_BYTES,
    MAX_WINDOW_COORDINATE,
};

pub(crate) mod geometry;
#[cfg(target_os = "macos")]
pub(crate) mod macos;

/// The label of the one float window. Caller policies admit this label alone.
pub(crate) const FLOAT_LABEL: &str = "float";
/// Rust tells the float window which card to show with this event.
pub(crate) const EVENT_FLOAT_CARD: &str = "zephium:float-card";

/// The smallest and largest card the window takes, in logical pixels. The
/// float page measures its card and reports the size; anything outside these
/// bounds is pulled back in so a page cannot ask for a window that covers the
/// screen or one too small to see.
pub(crate) const MIN_CARD_WIDTH: f64 = 120.0;
pub(crate) const MIN_CARD_HEIGHT: f64 = 120.0;
pub(crate) const MAX_CARD_WIDTH: f64 = 640.0;
pub(crate) const MAX_CARD_HEIGHT: f64 = 720.0;

/// What the float window shows. Only the kinds listed here exist, so the
/// frame cannot ask the window to render arbitrary content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FloatCardV1 {
    /// A QR code for an address.
    Qr { url: String },
    /// The question of an outside AI app that waits for the person (T-1078).
    /// It carries nothing: the float page reads the waiting list from
    /// `mcp_server_approvals`. Closing the card is no answer; the request
    /// keeps waiting until it is decided or runs out.
    Approval,
}

impl FloatCardV1 {
    /// The kind's name for diagnostics, which never carry the card itself.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Qr { .. } => "qr",
            Self::Approval => "approval",
        }
    }

    /// Whether the request may be shown. Rust re-checks everything the frame
    /// sent: the address must be a plain `http` or `https` address with a
    /// host, no longer than a navigation input and free of control characters
    /// and surrounding blanks, so the QR code encodes exactly what was parsed.
    pub(crate) fn admitted(&self) -> bool {
        match self {
            Self::Qr { url } => qr_url_admitted(url),
            Self::Approval => true,
        }
    }
}

fn qr_url_admitted(raw: &str) -> bool {
    if raw.is_empty()
        || raw.len() > MAX_NAVIGATION_INPUT_BYTES
        || raw.chars().any(char::is_control)
        || raw.trim() != raw
    {
        return false;
    }
    match Url::parse(raw) {
        Ok(url) => matches!(url.scheme(), "http" | "https") && url.host_str().is_some(),
        Err(_) => false,
    }
}

/// Where the card floats. `Page` centres it over the visible page; `Rect`
/// centres it over a rectangle of the main window's page area, in logical
/// pixels from the window's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum FloatAnchorV1 {
    Page,
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

impl FloatAnchorV1 {
    /// Whether the numbers are usable: finite, within the window coordinate
    /// ceiling and not negative in size.
    pub(crate) fn admitted(&self) -> bool {
        match *self {
            Self::Page => true,
            Self::Rect {
                x,
                y,
                width,
                height,
            } => {
                [x, y, width, height]
                    .iter()
                    .all(|value| value.is_finite() && value.abs() <= MAX_WINDOW_COORDINATE)
                    && width >= 0.0
                    && height >= 0.0
            }
        }
    }

    /// The region the card centres over, or `None` for the whole window.
    pub(crate) fn region(&self) -> Option<geometry::Rect> {
        match *self {
            Self::Page => None,
            Self::Rect {
                x,
                y,
                width,
                height,
            } => Some(geometry::Rect {
                x,
                y,
                width,
                height,
            }),
        }
    }
}

/// What the float window is told: the card to show now, or none, and the
/// generation of that answer. The window echoes the generation back when it
/// reports a size, so a report about a replaced card is recognised.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub(crate) struct FloatCardStateV1 {
    #[specta(type = f64)]
    pub(crate) generation: u64,
    pub(crate) card: Option<FloatCardV1>,
}

/// Pulls a reported card size into the bounds the window takes. A size that
/// is not a number gives the smallest card rather than none.
pub(crate) fn clamp_card_size(width: f64, height: f64) -> (f64, f64) {
    let pull = |value: f64, min: f64, max: f64| {
        if value.is_finite() {
            value.clamp(min, max)
        } else {
            min
        }
    };
    (
        pull(width, MIN_CARD_WIDTH, MAX_CARD_WIDTH),
        pull(height, MIN_CARD_HEIGHT, MAX_CARD_HEIGHT),
    )
}

/// The one card the window shows, which generation of it is current and
/// whether the window is on screen. Every change that opens or removes a card
/// starts a new generation; a size report or a close that names an older
/// generation is ignored, so a late answer about a replaced card never moves,
/// shows or closes the card that replaced it.
#[derive(Debug, Default)]
pub(crate) struct Model {
    generation: u64,
    card: Option<FloatCardV1>,
    shown: bool,
}

impl Model {
    /// Takes a card to show and returns the generation that now names it, or
    /// `None` when the request is not admitted. The window is not shown until
    /// it reports its size for that generation.
    pub(crate) fn open(&mut self, card: FloatCardV1) -> Option<u64> {
        if !card.admitted() {
            return None;
        }
        self.generation = self.generation.saturating_add(1);
        self.card = Some(card);
        self.shown = false;
        Some(self.generation)
    }

    /// Removes the card whatever it is. Returns whether one was there.
    pub(crate) fn close(&mut self) -> bool {
        let had = self.card.is_some() || self.shown;
        if had {
            self.generation = self.generation.saturating_add(1);
        }
        self.card = None;
        self.shown = false;
        had
    }

    /// Removes the card only if `generation` still names it. Returns whether
    /// it was removed; an older generation changes nothing.
    pub(crate) fn close_generation(&mut self, generation: u64) -> bool {
        self.is_current(generation) && self.close()
    }

    /// Records that the window is on screen with the card of `generation`.
    /// Returns whether the report was current and a card was waiting.
    pub(crate) fn mark_shown(&mut self, generation: u64) -> bool {
        if !self.is_current(generation) || self.card.is_none() {
            return false;
        }
        self.shown = true;
        true
    }

    /// Whether `generation` is the answer the window is working on now.
    pub(crate) fn is_current(&self, generation: u64) -> bool {
        generation == self.generation
    }

    pub(crate) fn shown(&self) -> bool {
        self.shown
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// The state to give the float window.
    pub(crate) fn state(&self) -> FloatCardStateV1 {
        FloatCardStateV1 {
            generation: self.generation,
            card: self.card.clone(),
        }
    }
}

/// How long a card may wait for the float page to report its size. A page
/// that never does, because it failed to load or to render, leaves no window
/// on screen: the card is dropped.
const LAYOUT_TIMEOUT: Duration = Duration::from_secs(2);
/// Focus moves through the float and main windows in more than one step when
/// the card is clicked away; the card closes only once nothing changed for
/// this long and the float window is still without focus.
const FOCUS_SETTLE: Duration = Duration::from_millis(35);
/// How long after the main window is activated the float window is checked
/// once more: the system may show an owned window just after the activation.
const RESTORE_SETTLE: Duration = Duration::from_millis(150);
/// The largest generation that crosses to the frame as a number unchanged.
const MAX_SAFE_GENERATION: f64 = 9_007_199_254_740_991.0;

/// Why a card went away, for the diagnostics line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseReason {
    /// The float page asked to close on the Escape key.
    Escape,
    /// The float page asked to close from the card's own button.
    Button,
    /// The float window lost focus: a click outside the card.
    Blur,
    /// The main window moved, resized or changed display.
    OwnerMoved,
    /// The main window was minimised.
    OwnerMinimised,
    /// The main window asked to close it: a tab switch or navigation.
    Tab,
    /// A browser dialog opened over the window.
    Modal,
    /// Another card was opened.
    Replaced,
}

impl CloseReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::Escape => "escape",
            Self::Button => "button",
            Self::Blur => "blur",
            Self::OwnerMoved => "owner-moved",
            Self::OwnerMinimised => "owner-minimised",
            Self::Tab => "tab",
            Self::Modal => "modal",
            Self::Replaced => "replaced",
        }
    }
}

#[derive(Default)]
struct Inner {
    model: Model,
    /// Where the current card floats, kept until it is placed or closed.
    anchor: Option<FloatAnchorV1>,
    /// Counts every focus change of the float window, so the settle loop can
    /// tell that focus is still moving.
    focus_revision: u64,
    focus_timer: bool,
    /// True while a delayed `hide_if_idle` check is already scheduled after
    /// the owner was restored or activated.
    restore_timer: bool,
}

/// The float window's controller, managed by the app: the one card and where
/// the window is built from.
pub(crate) struct Controller {
    url: Url,
    #[cfg(target_os = "windows")]
    runtime: std::path::PathBuf,
    inner: Mutex<Inner>,
}

impl Controller {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub(crate) fn install(
    app: &tauri::AppHandle,
    url: Url,
    #[cfg(target_os = "windows")] runtime: std::path::PathBuf,
) {
    app.manage(Controller {
        url,
        #[cfg(target_os = "windows")]
        runtime,
        inner: Mutex::new(Inner::default()),
    });
}

/// Closes the card when the main window moves, resizes, changes display or is
/// minimised: the card is placed against the window as it was.
pub(crate) fn watch_owner(main: &WebviewWindow) {
    let app = main.app_handle().clone();
    let owner = main.clone();
    main.on_window_event(move |event| {
        let minimised = || owner.is_minimized().unwrap_or(false);
        let reason = match event {
            tauri::WindowEvent::Resized(_)
            | tauri::WindowEvent::Moved(_)
            | tauri::WindowEvent::ScaleFactorChanged { .. } => {
                if minimised() {
                    CloseReason::OwnerMinimised
                } else {
                    CloseReason::OwnerMoved
                }
            }
            tauri::WindowEvent::Focused(false) if minimised() => CloseReason::OwnerMinimised,
            // The main window is back or active again: put away a float window
            // the system showed without a card (see `hide_if_idle`).
            tauri::WindowEvent::Focused(true) => {
                schedule_hide_if_idle(&app);
                // A question that came while another app was in front.
                crate::mcp_server::approvals_ui::owner_active();
                return;
            }
            _ => return,
        };
        if !close(&app, reason, false) && reason == CloseReason::OwnerMoved {
            schedule_hide_if_idle(&app);
        }
    });
}

/// Hides a stray float window now and again after the system's restore
/// animation has settled, coalescing overlapping triggers into one timer.
fn schedule_hide_if_idle(app: &tauri::AppHandle) {
    hide_if_idle(app);
    let Some(controller) = app.try_state::<Controller>() else {
        return;
    };
    {
        let mut inner = controller.lock();
        if inner.model.state().card.is_some() || inner.restore_timer {
            return;
        }
        inner.restore_timer = true;
    }
    let later = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(RESTORE_SETTLE).await;
        hide_if_idle(&later);
        tokio::time::sleep(RESTORE_SETTLE).await;
        hide_if_idle(&later);
        if let Some(controller) = later.try_state::<Controller>() {
            controller.lock().restore_timer = false;
        }
    });
}

/// Hides the float window when it is on screen but no card is up.
///
/// On Windows the float window is owned by the main window, and the system
/// hides an owned window when its owner is minimised and shows it again when
/// the owner is restored. A card closed while the owner is minimised is hidden
/// by [`close`] on a window the system has already hidden, so the system still
/// remembers it as hidden by the owner and brings it back, empty and focused,
/// on restore. Hiding it again once the owner is back clears that. A card that
/// is up or being placed is left alone.
fn hide_if_idle(app: &tauri::AppHandle) {
    let Some(controller) = app.try_state::<Controller>() else {
        return;
    };
    if controller.lock().model.state().card.is_some() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(float) = handle.get_webview_window(FLOAT_LABEL) else {
            return;
        };
        // A card may have been named between the check above and now.
        let waiting = handle
            .try_state::<Controller>()
            .is_some_and(|controller| controller.lock().model.state().card.is_some());
        if waiting || !float.is_visible().unwrap_or(false) {
            return;
        }
        #[cfg(target_os = "macos")]
        if macos::is_attached(&float) {
            macos::detach(&float);
        }
        #[cfg(not(target_os = "macos"))]
        hide_native(&float);
        crate::write_diagnostic(format_args!("float card: hid a stray window"));
    });
}

/// Hides the float window, also when the system showed it without a card.
///
/// The window toolkit keeps its own "visible" flag and skips a hide when the
/// flag already says hidden, which is the case for a stray window: it was
/// hidden on close and the system showed it again behind the toolkit's back.
/// A window the system hid with its minimised owner is likewise remembered by
/// the system as hidden by the owner. On Windows the window is therefore also
/// hidden directly after the toolkit's hide, which clears both.
#[cfg(not(target_os = "macos"))]
fn hide_native(float: &WebviewWindow) {
    let _ = float.hide();
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = float.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        // SAFETY: `hwnd` is the live float window and this runs on the main
        // thread that owns it; the call only changes its visibility.
        unsafe {
            let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
        }
    }
}

/// Takes the card away and puts the window away. Idempotent: nothing happens
/// when no card is up. `explicit` is a close the person or the frame asked
/// for; only then does focus go back to the main window, and only if the
/// float window held it. Returns whether a card was up.
pub(crate) fn close(app: &tauri::AppHandle, reason: CloseReason, explicit: bool) -> bool {
    let closed = close_card(app, Scope::Any, explicit);
    if closed {
        crate::write_diagnostic(format_args!("float card: closed {}", reason.as_str()));
    }
    closed
}

/// Which card a close may take.
#[derive(Clone, Copy)]
enum Scope {
    /// Whatever card is up.
    Any,
    /// The card of this generation, shown or not.
    Generation(u64),
    /// The card of this generation, only while it has not been shown.
    Unshown(u64),
}

fn close_card(app: &tauri::AppHandle, scope: Scope, explicit: bool) -> bool {
    let Some(controller) = app.try_state::<Controller>() else {
        return false;
    };
    let state = {
        let mut inner = controller.lock();
        let closed = match scope {
            Scope::Any => inner.model.close(),
            Scope::Generation(generation) => inner.model.close_generation(generation),
            Scope::Unshown(generation) => {
                inner.model.is_current(generation) && !inner.model.shown() && inner.model.close()
            }
        };
        if !closed {
            return false;
        }
        inner.anchor = None;
        inner.model.state()
    };
    hide_window(app, explicit);
    emit_state(app, &state);
    true
}

/// Puts the float window away, on the main thread.
fn hide_window(app: &tauri::AppHandle, explicit: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(float) = handle.get_webview_window(FLOAT_LABEL) else {
            return;
        };
        let had_focus = float.is_focused().unwrap_or(false);
        #[cfg(target_os = "macos")]
        if macos::is_attached(&float) {
            macos::detach(&float);
        }
        #[cfg(not(target_os = "macos"))]
        hide_native(&float);
        if explicit && had_focus {
            if let Some(main) = handle.get_webview_window(MAIN_LABEL) {
                let _ = main.set_focus();
            }
        }
    });
}

fn emit_state(app: &tauri::AppHandle, state: &FloatCardStateV1) {
    crate::emit_to_privileged(app, FLOAT_LABEL, EVENT_FLOAT_CARD, state);
}

fn refused(reason: &str) {
    crate::write_diagnostic(format_args!("float card: refused {reason}"));
}

/// Runs `work` on the main thread and waits for its answer. `None` when the
/// main loop dropped it unrun.
async fn on_main<T: Send + 'static>(
    app: &tauri::AppHandle,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (done, answer) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = done.send(work());
    })
    .ok()?;
    answer.await.ok()
}

/// Whether the main window is the window the person works in. The keyboard may
/// be in a web page inside it, which the window toolkit reports as no focus, so
/// Windows is asked for the foreground window itself.
pub(crate) async fn in_front(app: &tauri::AppHandle) -> bool {
    let handle = app.clone();
    on_main(app, move || {
        handle
            .get_webview_window(MAIN_LABEL)
            .is_some_and(|main| is_foreground(&main))
    })
    .await
    .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn is_foreground(main: &WebviewWindow) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    // SAFETY: the call takes no argument and only reads which window is in front.
    let front = unsafe { GetForegroundWindow() };
    main.hwnd().is_ok_and(|own| own.0 == front.0)
}

#[cfg(not(target_os = "windows"))]
fn is_foreground(main: &WebviewWindow) -> bool {
    main.is_focused().unwrap_or(false)
}

/// Names the card and keeps where it floats. `None` when the request is not
/// admitted or the controller is not installed.
fn begin(app: &tauri::AppHandle, card: FloatCardV1, anchor: FloatAnchorV1) -> Option<u64> {
    let controller = app.try_state::<Controller>()?;
    let mut inner = controller.lock();
    let generation = inner.model.open(card)?;
    inner.anchor = Some(anchor);
    Some(generation)
}

/// The state to give the page, if `generation` is still the card in hand.
fn current_state(app: &tauri::AppHandle, generation: u64) -> Option<FloatCardStateV1> {
    let controller = app.try_state::<Controller>()?;
    let inner = controller.lock();
    if inner.model.generation() != generation {
        return None;
    }
    let state = inner.model.state();
    state.card.is_some().then_some(state)
}

/// Where the card of `generation` floats, while it is the card in hand and
/// has not been closed.
fn waiting_anchor(app: &tauri::AppHandle, generation: u64) -> Option<FloatAnchorV1> {
    let controller = app.try_state::<Controller>()?;
    let inner = controller.lock();
    if !inner.model.is_current(generation) || inner.model.state().card.is_none() {
        return None;
    }
    Some(inner.anchor.unwrap_or(FloatAnchorV1::Page))
}

/// A generation the page named, if it is a whole number the model can hold.
fn whole_generation(value: f64) -> Option<u64> {
    (value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value <= MAX_SAFE_GENERATION)
        .then_some(value as u64)
}

/// Opens a card in the float window: the main window names the card and where
/// it floats. Answers whether the card was taken; the window itself appears
/// once the float page has reported its size. Refused while the app shuts
/// down and for a card or anchor Rust does not admit.
///
/// The command is async so the window is built on a later turn of the main
/// event loop, never inside this IPC callback (see `mail_window::mail_pop_out`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn float_card_open(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    card: FloatCardV1,
    anchor: FloatAnchorV1,
) -> bool {
    if !authorize(&caller, CallerPolicy::Main, "float_card_open") {
        return false;
    }
    if shutdown_started(&app) {
        refused("shutdown");
        return false;
    }
    if !card.admitted() {
        refused("card");
        return false;
    }
    if !anchor.admitted() {
        refused("anchor");
        return false;
    }
    // An approval card opens by itself, so it must never take the keyboard
    // from another app. The frame asks again once Zephium is in front.
    if card == FloatCardV1::Approval && !in_front(&app).await {
        refused("background");
        return false;
    }
    let kind = card.kind();
    // One card at a time: the one in hand goes before the new one is named.
    close(&app, CloseReason::Replaced, false);
    let Some(generation) = begin(&app, card, anchor) else {
        refused("unavailable");
        return false;
    };
    if !ensure_built(&app).await {
        close_card(&app, Scope::Generation(generation), false);
        if !shutdown_started(&app) {
            crate::write_diagnostic(format_args!("float card: build failed"));
        }
        return false;
    }
    // Another card, or a close, may have come in while the window was built.
    let Some(state) = current_state(&app, generation) else {
        return false;
    };
    emit_state(&app, &state);
    crate::write_diagnostic(format_args!("float card: opened {kind}"));
    let watch = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(LAYOUT_TIMEOUT).await;
        if close_card(&watch, Scope::Unshown(generation), false) {
            crate::write_diagnostic(format_args!("float card: no layout"));
        }
    });
    true
}

/// Closes the card. The float page asks on Escape or from the card's own
/// button (`button`, `None` from the main window); the main window asks when
/// the tab changes. Idempotent. Focus goes back to the main window only when
/// the float window held it.
#[tauri::command]
#[specta::specta]
pub(crate) fn float_card_close(caller: WebviewWindow, button: Option<bool>) {
    if !authorize(&caller, CallerPolicy::MainOrFloat, "float_card_close") {
        return;
    }
    let reason = if caller.label() != FLOAT_LABEL {
        CloseReason::Tab
    } else if button == Some(true) {
        CloseReason::Button
    } else {
        CloseReason::Escape
    };
    close(caller.app_handle(), reason, true);
}

/// The card the float window should show now, asked once when its page loads;
/// later changes arrive as the `zephium:float-card` event.
#[tauri::command]
#[specta::specta]
pub(crate) fn float_card_state(
    caller: WebviewWindow,
    controller: State<'_, Controller>,
) -> FloatCardStateV1 {
    if !authorize(&caller, CallerPolicy::Float, "float_card_state") {
        return Model::default().state();
    }
    controller.lock().model.state()
}

/// The float page's answer: the size of the card it drew for `generation`.
/// A report about a card that has been replaced or closed changes nothing.
/// The size is pulled into bounds, the window is placed over the visible page
/// (or the anchor's region) and shown with focus the first time. Answers
/// whether the window is up.
#[tauri::command]
#[specta::specta]
pub(crate) async fn float_card_layout(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    generation: f64,
    width: f64,
    height: f64,
) -> bool {
    if !authorize(&caller, CallerPolicy::Float, "float_card_layout") || shutdown_started(&app) {
        return false;
    }
    let Some(generation) = whole_generation(generation) else {
        return false;
    };
    let Some(anchor) = waiting_anchor(&app, generation) else {
        return false;
    };
    let card = clamp_card_size(width, height);
    let region = match anchor {
        FloatAnchorV1::Page => match app.try_state::<Handle>() {
            Some(shell) => shell.page_region().await.map(|page| geometry::Rect {
                x: page.x,
                y: page.y,
                width: page.width,
                height: page.height,
            }),
            // Without a shell the whole window is the best the card has.
            None => None,
        },
        FloatAnchorV1::Rect { .. } => anchor.region(),
    };
    let handle = app.clone();
    let shown = on_main(&app, move || present(&handle, generation, region, card))
        .await
        .unwrap_or(false);
    if !shown {
        if close_card(&app, Scope::Generation(generation), false) {
            refused("placement");
        }
        return false;
    }
    true
}

/// Places and shows the float window for `generation`, on the main thread.
fn present(
    app: &tauri::AppHandle,
    generation: u64,
    region: Option<geometry::Rect>,
    card: (f64, f64),
) -> bool {
    let Some(controller) = app.try_state::<Controller>() else {
        return false;
    };
    let (Some(main), Some(float)) = (
        app.get_webview_window(MAIN_LABEL),
        app.get_webview_window(FLOAT_LABEL),
    ) else {
        return false;
    };
    let (current, was_shown) = {
        let mut inner = controller.lock();
        let was_shown = inner.model.shown();
        (inner.model.mark_shown(generation), was_shown)
    };
    if !current || main.is_minimized().unwrap_or(false) {
        return false;
    }
    let Some(placed) = placement(&main, region, card) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    if !macos::place(&float, placed) || !macos::attach(&float, &main) {
        return false;
    }
    // A window that lands on a display of another scale is rescaled by the
    // system, so it moves first and is then sized in that display's units.
    #[cfg(not(target_os = "macos"))]
    {
        let _ = float.set_position(tauri::PhysicalPosition::new(placed.x, placed.y));
        let _ = float.set_size(tauri::PhysicalSize::new(placed.width, placed.height));
        let _ = float.show();
    }
    // A second report, from a card that changed size, must not take focus
    // again from where the person put it.
    if !was_shown {
        let _ = float.set_focus();
    }
    true
}

/// The float window's place for a card of `card` logical pixels, over
/// `region` of the main window's page area or over the whole window. On
/// macOS everything is counted in points with scales of 1.0, which is what
/// the adapter's placement takes; elsewhere in physical pixels.
fn placement(
    main: &WebviewWindow,
    region: Option<geometry::Rect>,
    card: (f64, f64),
) -> Option<geometry::Placed> {
    let scale = main.scale_factor().ok()?;
    let origin = main.inner_position().ok()?;
    let size = main.inner_size().ok()?;
    let monitor = main.current_monitor().ok()??;
    let work = monitor.work_area();
    let monitor_scale = monitor.scale_factor();
    if !scale.is_finite() || scale <= 0.0 || !monitor_scale.is_finite() || monitor_scale <= 0.0 {
        return None;
    }
    let points = cfg!(target_os = "macos");
    let (origin_unit, work_unit) = if points {
        (scale, monitor_scale)
    } else {
        (1.0, 1.0)
    };
    geometry::place(&geometry::Input {
        origin: (
            f64::from(origin.x) / origin_unit,
            f64::from(origin.y) / origin_unit,
        ),
        main_scale: if points { 1.0 } else { scale },
        window: (
            f64::from(size.width) / scale,
            f64::from(size.height) / scale,
        ),
        region,
        card,
        target_scale: if points { 1.0 } else { monitor_scale },
        work: geometry::Rect {
            x: f64::from(work.position.x) / work_unit,
            y: f64::from(work.position.y) / work_unit,
            width: f64::from(work.size.width) / work_unit,
            height: f64::from(work.size.height) / work_unit,
        },
    })
}

/// Makes sure the one float window exists, building it on the main thread on
/// a later turn of the event loop. False when it could not be made.
async fn ensure_built(app: &tauri::AppHandle) -> bool {
    if app.get_webview_window(FLOAT_LABEL).is_some() {
        return true;
    }
    let (done, built) = tokio::sync::oneshot::channel::<bool>();
    let handle = app.clone();
    let build_on_main = move || {
        let _ = done.send(build(&handle));
    };
    #[cfg(target_os = "windows")]
    let scheduled = crate::overlay::request(app, move |_| build_on_main());
    #[cfg(not(target_os = "windows"))]
    let scheduled = app.run_on_main_thread(build_on_main).is_ok();
    // A build that was dropped unrun (shutdown, a full queue) counts as failed.
    scheduled && built.await.unwrap_or(false)
}

/// Builds the hidden float window: privileged chrome like the other side
/// windows, without decorations, taskbar entry or focus until it is shown.
fn build(app: &tauri::AppHandle) -> bool {
    if cfg!(not(any(target_os = "macos", target_os = "windows"))) || shutdown_started(app) {
        return false;
    }
    let Some(controller) = app.try_state::<Controller>() else {
        return false;
    };
    if app.get_webview_window(FLOAT_LABEL).is_some() {
        return true;
    }
    let Ok(bootstrap) = Url::parse(crate::PRIVILEGED_BOOTSTRAP_URL) else {
        return false;
    };
    let builder =
        tauri::WebviewWindowBuilder::new(app, FLOAT_LABEL, tauri::WebviewUrl::External(bootstrap))
            .title("Zephium")
            .incognito(true)
            .devtools(cfg!(debug_assertions))
            .general_autofill_enabled(false)
            .initialization_script_for_all_frames(zephium_engine::PAGE_PRINT_DENY_SCRIPT)
            .on_download(|_, _| false)
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
            .on_web_resource_request(|_, response| {
                crate::harden_privileged_headers(response.headers_mut())
            })
            .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Suspend)
            .inner_size(MIN_CARD_WIDTH, MIN_CARD_HEIGHT)
            .decorations(false)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .skip_taskbar(true)
            .focused(false)
            .shadow(true)
            // The card's rounded corners show through a clear window on macOS.
            .transparent(cfg!(target_os = "macos"))
            .visible(false);
    // An owned popup: above the main window and its page views, hidden with
    // the window when it is minimised.
    #[cfg(target_os = "windows")]
    let builder = {
        let Some(main) = app.get_webview_window(MAIN_LABEL) else {
            return false;
        };
        match builder.parent(&main) {
            Ok(builder) => builder
                .data_directory(controller.runtime.clone())
                .additional_browser_args(crate::qa_control::privileged_browser_args()),
            Err(error) => {
                crate::write_diagnostic(format_args!("float card: build error: {error}"));
                return false;
            }
        }
    };
    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            crate::write_diagnostic(format_args!("float card: build error: {error}"));
            return false;
        }
    };
    let fail = |window: &WebviewWindow| {
        let _ = window.destroy();
        false
    };
    #[cfg(target_os = "macos")]
    {
        if !crate::platform::imp::harden_privileged(&window) {
            return fail(&window);
        }
        macos::configure(&window);
    }
    #[cfg(target_os = "windows")]
    {
        crate::platform::imp::round_corners(&window);
        if let Err(error) = crate::platform::imp::harden_privileged(
            &window,
            &controller.runtime,
            crate::platform::imp::PrivilegedEnvironment::Joined(crate::overlay::PANEL_LABEL),
        ) {
            crate::write_diagnostic(format_args!("float card: build error: {error}"));
            return fail(&window);
        }
    }
    let events = app.clone();
    window.on_window_event(move |event| match event {
        tauri::WindowEvent::Focused(focused) => float_focus_changed(&events, *focused),
        // A window closed from outside (Alt+F4) is a closed card, not a lost
        // window: it stays for the next card.
        tauri::WindowEvent::CloseRequested { api, .. } if !shutdown_started(&events) => {
            api.prevent_close();
            close(&events, CloseReason::Escape, true);
        }
        tauri::WindowEvent::Destroyed => {
            close_card(&events, Scope::Any, false);
        }
        _ => {}
    });
    if window.navigate(controller.url.clone()).is_err() {
        return fail(&window);
    }
    true
}

/// The float window gained or lost focus. A loss closes the card once focus
/// has stopped moving and the window is still without it. A gain with no card
/// in hand means the system brought an idle window back (for example on owner
/// restore), so it is hidden again at once.
fn float_focus_changed(app: &tauri::AppHandle, focused: bool) {
    let Some(controller) = app.try_state::<Controller>() else {
        return;
    };
    let mut observed = {
        let mut inner = controller.lock();
        inner.focus_revision = inner.focus_revision.wrapping_add(1);
        if focused {
            if inner.model.state().card.is_none() {
                drop(inner);
                hide_if_idle(app);
            }
            return;
        }
        if !inner.model.shown() || inner.focus_timer {
            return;
        }
        inner.focus_timer = true;
        inner.focus_revision
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(FOCUS_SETTLE).await;
            if focus_settled(&app, &mut observed) {
                break;
            }
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let blurred = handle
                .get_webview_window(FLOAT_LABEL)
                .is_some_and(|float| !float.is_focused().unwrap_or(false));
            if blurred {
                close(&handle, CloseReason::Blur, false);
            }
        });
    });
}

/// Whether focus has stood still since `observed`; if not, moves `observed` on.
fn focus_settled(app: &tauri::AppHandle, observed: &mut u64) -> bool {
    let Some(controller) = app.try_state::<Controller>() else {
        return true;
    };
    let mut inner = controller.lock();
    if inner.focus_revision == *observed {
        inner.focus_timer = false;
        true
    } else {
        *observed = inner.focus_revision;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qr(url: &str) -> FloatCardV1 {
        FloatCardV1::Qr { url: url.into() }
    }

    #[test]
    fn plain_web_addresses_are_admitted() {
        for url in [
            "https://example.com/",
            "http://example.com/a?b=c#d",
            "https://example.com:8443/path",
            "https://user@example.com/",
            "http://127.0.0.1:3000/",
            "https://[::1]/",
            "https://bücher.example/",
        ] {
            assert!(qr(url).admitted(), "{url}");
        }
    }

    #[test]
    fn an_approval_card_carries_nothing_but_its_kind() {
        assert!(FloatCardV1::Approval.admitted());
        assert_eq!(FloatCardV1::Approval.kind(), "approval");
        assert_eq!(
            serde_json::to_value(FloatCardV1::Approval).unwrap(),
            serde_json::json!({"kind": "approval"})
        );
    }

    #[test]
    fn addresses_that_do_not_parse_are_refused() {
        for url in [
            "",
            "   ",
            "example.com",
            "https://",
            "https:// example.com/",
            "https://exa mple.com/",
            "://example.com",
            "not a url",
        ] {
            assert!(!qr(url).admitted(), "{url:?}");
        }
    }

    #[test]
    fn addresses_that_are_not_http_are_refused() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<p>hi</p>",
            "ftp://example.com/",
            "about:blank",
            "mailto:a@example.com",
            "blob:https://example.com/1",
            "zephium://settings",
            "tauri://localhost/",
            "chrome://settings",
        ] {
            assert!(!qr(url).admitted(), "{url}");
        }
    }

    #[test]
    fn blanks_and_control_characters_are_refused() {
        for url in [
            " https://example.com/",
            "https://example.com/ ",
            "https://example.com/\n",
            "https://exam\tple.com/",
            "https://example.com/\u{0}",
            "https://example.com/\u{7f}",
        ] {
            assert!(!qr(url).admitted(), "{url:?}");
        }
    }

    #[test]
    fn an_oversized_address_is_refused_at_the_ceiling() {
        let prefix = "https://example.com/";
        let at_limit = format!(
            "{prefix}{}",
            "a".repeat(MAX_NAVIGATION_INPUT_BYTES - prefix.len())
        );
        assert_eq!(at_limit.len(), MAX_NAVIGATION_INPUT_BYTES);
        assert!(qr(&at_limit).admitted());
        assert!(!qr(&format!("{at_limit}a")).admitted());
        assert!(!qr(&format!("{prefix}{}", "a".repeat(1 << 20))).admitted());
    }

    #[test]
    fn the_wire_shape_is_a_tagged_object() {
        let card: FloatCardV1 =
            serde_json::from_str(r#"{"kind":"qr","url":"https://example.com/"}"#).unwrap();
        assert_eq!(card, qr("https://example.com/"));
        assert_eq!(
            serde_json::to_string(&card).unwrap(),
            r#"{"kind":"qr","url":"https://example.com/"}"#
        );
        assert!(serde_json::from_str::<FloatCardV1>(r#"{"kind":"script","url":"x"}"#).is_err());
        assert!(serde_json::from_str::<FloatCardV1>(r#"{"kind":"qr"}"#).is_err());

        let page: FloatAnchorV1 = serde_json::from_str(r#"{"type":"page"}"#).unwrap();
        assert_eq!(page, FloatAnchorV1::Page);
        let rect: FloatAnchorV1 =
            serde_json::from_str(r#"{"type":"rect","x":1,"y":2,"width":3,"height":4}"#).unwrap();
        assert_eq!(
            rect,
            FloatAnchorV1::Rect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0
            }
        );
        assert!(serde_json::from_str::<FloatAnchorV1>(r#"{"type":"screen"}"#).is_err());
    }

    #[test]
    fn anchors_with_unusable_numbers_are_refused() {
        let rect = |x: f64, y: f64, width: f64, height: f64| FloatAnchorV1::Rect {
            x,
            y,
            width,
            height,
        };
        assert!(FloatAnchorV1::Page.admitted());
        assert!(rect(10.0, 20.0, 300.0, 200.0).admitted());
        assert!(rect(0.0, 0.0, 0.0, 0.0).admitted());
        assert!(rect(-5.0, -5.0, 10.0, 10.0).admitted());
        assert!(!rect(f64::NAN, 0.0, 10.0, 10.0).admitted());
        assert!(!rect(0.0, f64::INFINITY, 10.0, 10.0).admitted());
        assert!(!rect(0.0, 0.0, f64::NEG_INFINITY, 10.0).admitted());
        assert!(!rect(0.0, 0.0, -1.0, 10.0).admitted());
        assert!(!rect(0.0, 0.0, 10.0, -1.0).admitted());
        assert!(!rect(MAX_WINDOW_COORDINATE * 2.0, 0.0, 10.0, 10.0).admitted());
        assert!(FloatAnchorV1::Page.region().is_none());
        assert_eq!(
            rect(1.0, 2.0, 3.0, 4.0).region(),
            Some(geometry::Rect {
                x: 1.0,
                y: 2.0,
                width: 3.0,
                height: 4.0
            })
        );
    }

    #[test]
    fn reported_sizes_are_pulled_into_bounds() {
        assert_eq!(clamp_card_size(300.0, 400.0), (300.0, 400.0));
        assert_eq!(clamp_card_size(1.0, 1.0), (MIN_CARD_WIDTH, MIN_CARD_HEIGHT));
        assert_eq!(clamp_card_size(1e9, 1e9), (MAX_CARD_WIDTH, MAX_CARD_HEIGHT));
        assert_eq!(
            clamp_card_size(f64::NAN, f64::INFINITY),
            (MIN_CARD_WIDTH, MIN_CARD_HEIGHT)
        );
        assert_eq!(
            clamp_card_size(-50.0, f64::NEG_INFINITY),
            (MIN_CARD_WIDTH, MIN_CARD_HEIGHT)
        );
    }

    #[test]
    fn a_new_model_holds_no_card() {
        let model = Model::default();
        assert!(!model.shown());
        assert_eq!(
            model.state(),
            FloatCardStateV1 {
                generation: 0,
                card: None
            }
        );
    }

    #[test]
    fn opening_names_a_generation_and_waits_to_be_shown() {
        let mut model = Model::default();
        let generation = model.open(qr("https://example.com/")).unwrap();
        assert_eq!(generation, 1);
        assert!(!model.shown());
        assert_eq!(
            model.state(),
            FloatCardStateV1 {
                generation: 1,
                card: Some(qr("https://example.com/"))
            }
        );
        assert!(model.mark_shown(generation));
        assert!(model.shown());
    }

    #[test]
    fn an_unadmitted_card_changes_nothing() {
        let mut model = Model::default();
        let first = model.open(qr("https://example.com/")).unwrap();
        assert!(model.mark_shown(first));
        assert_eq!(model.open(qr("javascript:alert(1)")), None);
        assert_eq!(model.open(qr("")), None);
        assert_eq!(model.generation(), first);
        assert!(model.shown());
        assert_eq!(model.state().card, Some(qr("https://example.com/")));
    }

    #[test]
    fn a_stale_generation_is_ignored() {
        let mut model = Model::default();
        let old = model.open(qr("https://one.example/")).unwrap();
        let new = model.open(qr("https://two.example/")).unwrap();
        assert!(new > old);
        // The report about the replaced card neither shows nor closes the
        // card that replaced it.
        assert!(!model.mark_shown(old));
        assert!(!model.shown());
        assert!(!model.close_generation(old));
        assert_eq!(model.state().card, Some(qr("https://two.example/")));
        assert!(model.mark_shown(new));
        assert!(!model.close_generation(old));
        assert!(model.shown());
        assert!(model.close_generation(new));
        assert!(!model.shown());
        assert_eq!(model.state().card, None);
    }

    #[test]
    fn replacing_a_shown_card_hides_it_until_the_new_one_reports() {
        let mut model = Model::default();
        let first = model.open(qr("https://one.example/")).unwrap();
        assert!(model.mark_shown(first));
        let second = model.open(qr("https://two.example/")).unwrap();
        assert!(!model.shown());
        assert!(model.mark_shown(second));
    }

    #[test]
    fn closing_ends_the_generation_so_late_reports_are_stale() {
        let mut model = Model::default();
        let generation = model.open(qr("https://example.com/")).unwrap();
        assert!(model.mark_shown(generation));
        assert!(model.close());
        assert!(!model.shown());
        assert_eq!(model.state().card, None);
        assert!(!model.mark_shown(generation));
        assert!(!model.is_current(generation));
        // Nothing left to close, and closing again starts no new generation.
        let after = model.generation();
        assert!(!model.close());
        assert_eq!(model.generation(), after);
        assert!(!model.close_generation(after));
    }

    #[test]
    fn showing_without_a_card_is_refused() {
        let mut model = Model::default();
        assert!(!model.mark_shown(0));
        assert!(!model.shown());
    }

    #[test]
    fn the_generation_saturates_instead_of_wrapping() {
        let mut model = Model {
            generation: u64::MAX,
            card: None,
            shown: false,
        };
        assert_eq!(model.open(qr("https://example.com/")), Some(u64::MAX));
        assert!(model.close());
        assert_eq!(model.generation(), u64::MAX);
    }

    #[test]
    fn a_card_names_its_kind_for_diagnostics() {
        assert_eq!(qr("https://example.com/").kind(), "qr");
    }

    #[test]
    fn every_close_reason_has_its_own_diagnostic_word() {
        let words: Vec<_> = [
            CloseReason::Escape,
            CloseReason::Button,
            CloseReason::Blur,
            CloseReason::OwnerMoved,
            CloseReason::OwnerMinimised,
            CloseReason::Tab,
            CloseReason::Modal,
            CloseReason::Replaced,
        ]
        .into_iter()
        .map(CloseReason::as_str)
        .collect();
        assert_eq!(
            words,
            [
                "escape",
                "button",
                "blur",
                "owner-moved",
                "owner-minimised",
                "tab",
                "modal",
                "replaced"
            ]
        );
    }

    #[test]
    fn a_generation_from_the_page_must_be_a_whole_number() {
        assert_eq!(whole_generation(0.0), Some(0));
        assert_eq!(whole_generation(7.0), Some(7));
        assert_eq!(
            whole_generation(MAX_SAFE_GENERATION),
            Some(9_007_199_254_740_991)
        );
        for bad in [
            -1.0,
            1.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            MAX_SAFE_GENERATION + 2.0,
            1e300,
        ] {
            assert_eq!(whole_generation(bad), None, "{bad}");
        }
    }

    /// The source above the tests, for contracts that only the source can
    /// show: who may call a command and what it checks first.
    fn production() -> &'static str {
        static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        SOURCE.get_or_init(|| {
            include_str!("float_card.rs")
                .replace("\r\n", "\n")
                .split("\n#[cfg(test)]\nmod tests {")
                .next()
                .expect("production source")
                .to_owned()
        })
    }

    fn command(name: &str) -> String {
        production()
            .split(&format!("fn {name}("))
            .nth(1)
            .unwrap_or_else(|| panic!("{name} command"))
            .split("#[tauri::command]")
            .next()
            .expect("bounded command")
            .to_owned()
    }

    #[test]
    fn open_is_main_only_checks_shutdown_and_admits_before_it_builds() {
        let open = command("float_card_open");
        assert!(production().contains("pub(crate) async fn float_card_open("));
        assert!(open.contains(r#"CallerPolicy::Main, "float_card_open""#));
        assert!(open.contains("shutdown_started(&app)"));
        assert!(open.contains("card.admitted()"));
        assert!(open.contains("anchor.admitted()"));
        // An approval card is refused while another app is in front.
        assert!(open.contains("card == FloatCardV1::Approval && !in_front(&app).await"));
        assert!(open.contains(r#"refused("background")"#));
        let authorized = open.find("authorize(").expect("caller check");
        let shutdown = open.find("shutdown_started(&app)").expect("shutdown check");
        let admitted = open.find("card.admitted()").expect("card check");
        let replaced = open.find("CloseReason::Replaced").expect("replacement");
        let built = open.find("ensure_built(&app).await").expect("build");
        assert!(authorized < shutdown && shutdown < admitted);
        assert!(admitted < replaced && replaced < built);
        // A new card starts a new generation and is pushed to the page.
        assert!(open.contains("begin(&app, card, anchor)"));
        assert!(open.contains("emit_state(&app, &state)"));
        assert!(production().contains(r#"EVENT_FLOAT_CARD"#));
    }

    #[test]
    fn close_state_and_layout_name_their_callers() {
        assert!(command("float_card_close")
            .contains(r#"CallerPolicy::MainOrFloat, "float_card_close""#));
        assert!(command("float_card_state").contains(r#"CallerPolicy::Float, "float_card_state""#));
        assert!(
            command("float_card_layout").contains(r#"CallerPolicy::Float, "float_card_layout""#)
        );
        // Only an explicit close hands focus back to the main window.
        let close = command("float_card_close");
        assert!(close.contains("CloseReason::Escape"));
        assert!(close.contains("CloseReason::Button"));
        assert!(close.contains("CloseReason::Tab"));
        assert!(close.contains(", true)"));
    }

    #[test]
    fn layout_ignores_stale_reports_bounds_the_size_and_asks_for_the_page() {
        let layout = command("float_card_layout");
        assert!(layout.contains("shutdown_started(&app)"));
        assert!(layout.contains("whole_generation(generation)"));
        assert!(layout.contains("waiting_anchor(&app, generation)"));
        assert!(layout.contains("clamp_card_size(width, height)"));
        assert!(layout.contains("shell.page_region().await"));
        assert!(layout.contains("present(&handle, generation, region, card)"));
        assert!(layout.contains("Scope::Generation(generation)"));
        // The window is placed and shown only for the card still in hand.
        let present = production()
            .split("fn present(")
            .nth(1)
            .expect("present")
            .split("\nfn placement(")
            .next()
            .expect("bounded present");
        assert!(present.contains("mark_shown(generation)"));
        assert!(present.contains("if !was_shown"));
    }

    #[test]
    fn a_card_without_a_layout_report_is_dropped_after_two_seconds() {
        assert!(production().contains("const LAYOUT_TIMEOUT: Duration = Duration::from_secs(2);"));
        let open = command("float_card_open");
        assert!(open.contains("tokio::time::sleep(LAYOUT_TIMEOUT)"));
        assert!(open.contains("Scope::Unshown(generation)"));
        assert!(open.contains("float card: no layout"));
    }

    #[test]
    fn losing_focus_closes_the_card_after_the_settle_loop() {
        let source = production();
        assert!(source.contains("const FOCUS_SETTLE: Duration = Duration::from_millis(35);"));
        let focus = source
            .split("fn float_focus_changed(")
            .nth(1)
            .expect("focus handler")
            .split("\nfn focus_settled(")
            .next()
            .expect("bounded focus handler");
        assert!(focus.contains("tokio::time::sleep(FOCUS_SETTLE)"));
        assert!(focus.contains("focus_settled(&app, &mut observed)"));
        assert!(focus.contains("CloseReason::Blur"));
        // The close reads focus on the main thread, after the loop settled.
        assert!(focus.contains("is_focused()"));
        assert!(focus.contains("run_on_main_thread"));
        assert!(source.contains("tauri::WindowEvent::Focused(focused) => float_focus_changed("));
    }

    #[test]
    fn the_main_window_closes_the_card_when_it_moves_or_is_minimised() {
        let watch = production()
            .split("pub(crate) fn watch_owner(")
            .nth(1)
            .expect("owner watch")
            .split("\n/// Takes the card away")
            .next()
            .expect("bounded owner watch");
        for event in [
            "tauri::WindowEvent::Resized(_)",
            "tauri::WindowEvent::Moved(_)",
            "tauri::WindowEvent::ScaleFactorChanged { .. }",
            "CloseReason::OwnerMoved",
            "CloseReason::OwnerMinimised",
        ] {
            assert!(watch.contains(event), "{event}");
        }
        // A move or resize is not an explicit close: focus is not handed back.
        assert!(watch.contains("close(&app, reason, false)"));
    }

    #[test]
    fn a_float_window_the_system_brings_back_without_a_card_is_hidden_again() {
        let production = production();
        let watch = production
            .split("pub(crate) fn watch_owner(")
            .nth(1)
            .expect("owner watch")
            .split("\n/// Takes the card away")
            .next()
            .expect("bounded owner watch");
        // Restoring or activating the main window checks the float window,
        // at once and once more after the system has settled.
        assert!(watch.contains("tauri::WindowEvent::Focused(true)"));
        assert!(watch.contains("RESTORE_SETTLE"));
        assert!(watch.contains("schedule_hide_if_idle("));
        assert!(watch.contains("hide_if_idle("));
        let focus = production
            .split("fn float_focus_changed(")
            .nth(1)
            .expect("focus handler")
            .split("\nfn focus_settled(")
            .next()
            .expect("bounded focus handler");
        assert!(focus.contains("card.is_none()"));
        assert!(focus.contains("hide_if_idle(app)"));
        let idle = production
            .split("\nfn hide_if_idle(")
            .nth(1)
            .expect("hide_if_idle")
            .split("\n/// Takes the card away")
            .next()
            .expect("bounded hide_if_idle");
        // A card that is up or being placed is never hidden by it.
        assert!(idle.contains("model.state().card.is_some()"));
        assert!(idle.contains("float.is_visible()"));
        assert!(idle.contains("hide_native(&float)"));
        // The toolkit's hide is a no-op on a window it thinks is hidden, so
        // the window is also hidden with the Win32 call.
        let native = production
            .split("\nfn hide_native(")
            .nth(1)
            .expect("hide_native")
            .split("\n/// Takes the card away")
            .next()
            .expect("bounded hide_native");
        assert!(native.contains("float.hide()"));
        assert!(native.contains("ShowWindow(HWND(hwnd.0), SW_HIDE)"));
        let window = production
            .split("\nfn hide_window(")
            .nth(1)
            .expect("hide_window")
            .split("\nfn emit_state(")
            .next()
            .expect("bounded hide_window");
        assert!(window.contains("hide_native(&float)"));
    }

    #[test]
    fn the_window_is_built_hidden_privileged_and_hardened_like_the_side_windows() {
        let build = production()
            .split("\nfn build(")
            .nth(1)
            .expect("build")
            .split("\n/// The float window gained or lost focus")
            .next()
            .expect("bounded build");
        for part in [
            "crate::PRIVILEGED_BOOTSTRAP_URL",
            ".incognito(true)",
            "crate::harden_privileged_headers(",
            "BackgroundThrottlingPolicy::Suspend",
            ".decorations(false)",
            ".resizable(false)",
            ".skip_taskbar(true)",
            ".focused(false)",
            ".shadow(true)",
            ".visible(false)",
            ".on_download(|_, _| false)",
            "NewWindowResponse::Deny",
            // Windows: an owned popup above the page views.
            "builder.parent(&main)",
            ".data_directory(controller.runtime.clone())",
            "crate::platform::imp::round_corners(&window)",
            "PrivilegedEnvironment::Joined(crate::overlay::PANEL_LABEL)",
            // macOS: the adapter, never a parent at build time.
            "macos::configure(&window)",
            ".transparent(cfg!(target_os = \"macos\"))",
        ] {
            assert!(build.contains(part), "{part}");
        }
        // One window, reused: it is made only when it does not exist yet.
        assert!(build.contains("app.get_webview_window(FLOAT_LABEL).is_some()"));
        // It is built on a later turn of the event loop, after the panel on
        // Windows, which owns the shared WebView2 environment.
        let ensure = production()
            .split("async fn ensure_built(")
            .nth(1)
            .expect("ensure built")
            .split("\n/// Builds the hidden float window")
            .next()
            .expect("bounded ensure built");
        assert!(ensure.contains("crate::overlay::request("));
        assert!(ensure.contains("app.run_on_main_thread(build_on_main)"));
        // Showing attaches and hiding detaches the macOS child window.
        assert!(production().contains("macos::attach(&float, &main)"));
        assert!(production().contains("macos::detach(&float)"));
    }

    #[test]
    fn diagnostics_say_what_happened_and_never_carry_the_address() {
        let source = production();
        let calls: Vec<&str> = source
            .split("write_diagnostic(format_args!(")
            .skip(1)
            .collect();
        assert!(calls.len() >= 6, "{}", calls.len());
        for chunk in calls {
            let call = chunk.split("));").next().expect("diagnostic call");
            assert!(call.starts_with("\"float card: "), "{call}");
            let lowered = call.to_lowercase();
            assert!(!lowered.contains("url"), "{call}");
            assert!(!lowered.contains("{card"), "{call}");
            assert!(!lowered.contains("{anchor"), "{call}");
            assert!(!call.contains(":?"), "{call}");
        }
        for line in [
            "float card: opened {kind}",
            "float card: refused {reason}",
            "float card: build failed",
            "float card: no layout",
            "float card: closed {}",
        ] {
            assert!(source.contains(line), "{line}");
        }
        // The kind reaches the log, the card never does.
        assert!(command("float_card_open").contains("let kind = card.kind();"));
    }

    #[test]
    fn the_app_wires_the_float_window_in() {
        let lib = include_str!("lib.rs").replace("\r\n", "\n");
        for command in [
            "float_card_open",
            "float_card_close",
            "float_card_state",
            "float_card_layout",
        ] {
            assert!(
                lib.contains(&format!("float_card::{command},")),
                "{command}"
            );
        }
        let modal = lib
            .split("fn chrome_modal(")
            .nth(1)
            .expect("chrome modal")
            .split("static SITE_PERMISSIONS_QUERY_IN_FLIGHT")
            .next()
            .expect("bounded chrome modal");
        assert!(modal.contains("float_card::close("));
        assert!(modal.contains("float_card::CloseReason::Modal"));
        let ui = lib
            .split("\nfn emit_ui_command(")
            .nth(1)
            .expect("ui command fan-out")
            .split("\n}\n")
            .next()
            .expect("bounded ui command fan-out");
        assert!(ui.contains("float_card::FLOAT_LABEL"));
        assert!(lib.contains("|| label == float_card::FLOAT_LABEL"));
        assert!(lib.contains("float_card::install("));
        assert!(lib.contains("float_card::watch_owner(&window);"));
    }

    #[test]
    fn the_float_window_has_a_capability_with_no_permissions() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/float.json")).unwrap();
        assert_eq!(capability["identifier"], "float");
        assert_eq!(capability["windows"], serde_json::json!([FLOAT_LABEL]));
        assert_eq!(capability["permissions"], serde_json::json!([]));
    }
}
