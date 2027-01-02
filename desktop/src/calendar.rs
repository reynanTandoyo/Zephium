//! Fork-owned (T-0037/T-0038/T-0039/T-0041): IPC for calendars. Accounts,
//! calendars, refresh state and cached events live in the application store
//! (`zephium-store`, META migration v30) and survive restarts; an old
//! `calendar.json` in the profile data directory is imported once and renamed
//! to `calendar.json.migrated`. Passwords live only in the OS credential vault
//! (`app.zephium.calendar|<account id>`) and never cross IPC outward. All
//! domain logic is in `zephium-calendar`. Reminders (T-0044) are shown from a
//! background scheduler here; their ledger is one app setting. Meeting
//! invitations (T-0045, calendar side) are parsed and answered here; the mail
//! side sends the REPLY.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use zephium_calendar::api::{
    parse_instant, CalendarAccountV1, CalendarDiscoveryV1, CalendarEventDraftV1,
    CalendarEventRefV1, CalendarEventsV1, CalendarSyncReportV1, CalendarV1,
};
use zephium_calendar::http::{ReqwestClient, Secret};
use zephium_calendar::invite::{self, CancelMode, DeclineMode, Invitation, Response};
use zephium_calendar::jiff::Timestamp;
use zephium_calendar::persist::StoreCalendar;
use zephium_calendar::reminders::{self, Ledger, Plan, Reminder, TimeFormat, DEFAULT_CHOICES};
use zephium_calendar::service::{
    CalendarInvitationActionV1, CalendarInvitationV1, CalendarItipReplyV1,
};
use zephium_calendar::store::VaultSecrets;
use zephium_calendar::{CalendarError, CalendarService};
use zephium_core::ports::store::Store;

#[path = "calendar_display.rs"]
pub(crate) mod display;
#[path = "calendar_files.rs"]
pub(crate) mod files;

/// How often the background task looks for calendars that are due. A CalDAV
/// calendar is due once its last refresh is 15 minutes old (see
/// `zephium-calendar`), so each refreshes every 15 to 20 minutes.
const REFRESH_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);
/// How often the background task checks for shutdown while waiting.
const SHUTDOWN_POLL: std::time::Duration = std::time::Duration::from_secs(2);
/// How often the background tasks look for the Calendar switch while it is off.
const DISABLED_POLL: std::time::Duration = std::time::Duration::from_secs(10);
/// Settings: `calendar.reminders` ("false" turns reminders off) and
/// `calendar.default_reminder` (minutes, for timed events without an alarm).
const REMINDERS_SETTING: &str = "calendar.reminders";
const DEFAULT_REMINDER_SETTING: &str = "calendar.default_reminder";
/// Setting `calendar.time_zone`: an IANA zone id for floating times and day
/// starts; empty, missing or unknown keeps the machine's zone.
const TIME_ZONE_SETTING: &str = "calendar.time_zone";
/// The shared 12 or 24 hour choice (Settings > General); reminder toasts follow it.
const TIME_FORMAT_SETTING: &str = "ui.time-format";
/// The feature switch: Calendar is on unless Settings stored an explicit
/// `false`, `0` or `off` (an unset key is on, as for mail).
const ENABLED_SETTING: &str = "calendar.enabled";
/// The reminder ledger: when the last pass ran and which reminders were shown.
const LEDGER_SETTING: &str = "calendar.reminder-ledger";
/// Longest location a reminder toast shows after its start time.
const LOCATION_MAX: usize = 60;
/// The first reminder pass waits for the saved events to be read.
const REMINDER_START_DELAY: std::time::Duration = std::time::Duration::from_secs(8);
/// Bumped whenever calendars or events change, so the reminder scheduler
/// plans again instead of sleeping on an older plan.
static REPLAN: AtomicU64 = AtomicU64::new(0);

/// Minutes a reminder toast may be snoozed for (T-725), the second the default.
const SNOOZE_CHOICES: [u32; 3] = [5, 15, 60];
/// Most reminders kept snoozed at once; the latest ones go first.
const MAX_SNOOZED: usize = 32;
/// Snoozed reminders with the time each shows again. Kept in memory only: a
/// snooze lasts while Zephium runs, like the toast it came from.
static SNOOZED: std::sync::Mutex<Vec<(Timestamp, Reminder)>> = std::sync::Mutex::new(Vec::new());

/// Shows `reminder` again `minutes` after `now`, replacing an earlier snooze
/// of the same reminder; minutes that were not offered are refused.
fn snooze_reminder(reminder: Reminder, minutes: u32, now: Timestamp) -> bool {
    if !SNOOZE_CHOICES.contains(&minutes) {
        return false;
    }
    let Ok(due) = now.checked_add(zephium_calendar::jiff::SignedDuration::from_mins(
        i64::from(minutes),
    )) else {
        return false;
    };
    let Ok(mut snoozed) = SNOOZED.lock() else {
        return false;
    };
    snoozed.retain(|(_, kept)| kept.key != reminder.key);
    snoozed.push((due, reminder));
    snoozed.sort_by_key(|(due, _)| *due);
    snoozed.truncate(MAX_SNOOZED);
    drop(snoozed);
    REPLAN.fetch_add(1, Ordering::AcqRel);
    true
}

/// Takes the snoozed reminders due at `now`.
fn take_snoozed(now: Timestamp) -> Vec<Reminder> {
    let Ok(mut snoozed) = SNOOZED.lock() else {
        return Vec::new();
    };
    let (due, later): (Vec<_>, Vec<_>) = snoozed.drain(..).partition(|(at, _)| *at <= now);
    *snoozed = later;
    due.into_iter().map(|(_, reminder)| reminder).collect()
}

/// When the next snoozed reminder is due.
fn next_snoozed() -> Option<Timestamp> {
    SNOOZED.lock().ok()?.first().map(|(at, _)| *at)
}

/// Calendars, accounts or events changed; read them again.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:calendar-changed")]
pub(crate) struct CalendarChanged {
    pub(crate) version: u32,
}

/// The occurrence a clicked reminder names, in `calendar_events` format.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
pub(crate) struct CalendarOpenRequestV1 {
    pub(crate) calendar_id: String,
    pub(crate) uid: String,
    pub(crate) at: String,
}

/// A reminder toast was clicked and Calendar should open the named event.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:calendar-open-requested")]
pub(crate) struct CalendarOpenRequested {
    pub(crate) version: u32,
}

const OPEN_REQUEST_TTL: std::time::Duration = std::time::Duration::from_secs(60);
const OPEN_FIELD_MAX: usize = 1024;
static OPEN_REQUEST: std::sync::Mutex<Option<(CalendarOpenRequestV1, std::time::Instant)>> =
    std::sync::Mutex::new(None);

fn put_open(
    slot: &std::sync::Mutex<Option<(CalendarOpenRequestV1, std::time::Instant)>>,
    request: CalendarOpenRequestV1,
    now: std::time::Instant,
) {
    let valid = [
        request.calendar_id.as_str(),
        request.uid.as_str(),
        request.at.as_str(),
    ]
    .iter()
    .all(|field| !field.is_empty() && field.chars().count() <= OPEN_FIELD_MAX);
    if let Ok(mut guard) = slot.lock() {
        *guard = valid.then_some((request, now));
    }
}

fn take_open(
    slot: &std::sync::Mutex<Option<(CalendarOpenRequestV1, std::time::Instant)>>,
    now: std::time::Instant,
) -> Option<CalendarOpenRequestV1> {
    let mut guard = slot.lock().ok()?;
    let (request, stored) = guard.take()?;
    (now.saturating_duration_since(stored) <= OPEN_REQUEST_TTL).then_some(request)
}

/// An open request for a day alone: Calendar moves to `day` (`YYYY-MM-DD`)
/// and finds no event under the placeholder ids.
#[cfg(feature = "work-product")]
pub(crate) fn day_open_request(day: &str) -> CalendarOpenRequestV1 {
    CalendarOpenRequestV1 {
        calendar_id: "-".to_owned(),
        uid: "-".to_owned(),
        at: day.to_owned(),
    }
}

/// The open request of the first of `occurrences` with this calendar and uid,
/// keyed as the frame keys it (`linkOf`).
#[cfg(feature = "work-product")]
pub(crate) fn event_open_request(
    occurrences: &[zephium_calendar::api::CalendarOccurrenceV1],
    calendar_id: &str,
    uid: &str,
) -> Option<CalendarOpenRequestV1> {
    occurrences
        .iter()
        .find(|event| event.calendar_id == calendar_id && event.uid == uid)
        .map(|event| CalendarOpenRequestV1 {
            calendar_id: event.calendar_id.clone(),
            uid: event.uid.clone(),
            at: event
                .recurrence_id
                .clone()
                .unwrap_or_else(|| event.start.clone()),
        })
}

/// A reminder toast was clicked: stores any valid open request, tells Calendar
/// to pick it up, and switches to the Calendar mode.
pub(crate) fn open_from_toast(app: &tauri::AppHandle, request: Option<CalendarOpenRequestV1>) {
    if shutdown_started(app) || !enabled() {
        return;
    }
    if let Some(request) = request {
        put_open(&OPEN_REQUEST, request, std::time::Instant::now());
    }
    emit_to_privileged(
        app,
        MAIN_LABEL,
        "zephium:calendar-open-requested",
        &CalendarOpenRequested { version: 1 },
    );
    let _ = execute_command(app, "mode.calendar");
}

struct CalendarState(Arc<CalendarService>);

fn is_enabled(setting: Option<&str>) -> bool {
    !matches!(
        setting.map(str::trim),
        Some("false" | "0" | "off" | "False" | "FALSE" | "Off" | "OFF")
    )
}

/// Calendar is switched on in Settings. Read on every use, so switching it
/// off stops the background work and the commands at once and switching it on
/// restarts them without a restart of the app.
fn enabled() -> bool {
    is_enabled(app_setting(ENABLED_SETTING).as_deref())
}

/// Reads `calendar.time_zone` into the calendar crate. Cheap, so it runs on
/// every command and scheduler pass and a change applies without a restart.
fn apply_time_zone() {
    zephium_calendar::tz::set_preferred(app_setting(TIME_ZONE_SETTING).as_deref());
}

fn changed(app: &tauri::AppHandle) {
    REPLAN.fetch_add(1, Ordering::AcqRel);
    emit_to_privileged(
        app,
        MAIN_LABEL,
        "zephium:calendar-changed",
        &CalendarChanged { version: 1 },
    );
}

/// Builds the service over the profile directory and starts the periodic
/// refresh. A failure leaves every `calendar_*` command answering
/// `unsupported` rather than blocking startup.
pub(crate) fn install(app: &tauri::AppHandle, data_dir: &std::path::Path) {
    // Failed provider requests name their operation, status and reason (T-748).
    zephium_calendar::diagnostics::set_sink(write_diagnostic);
    let Some(store) = APP_STORE.get().cloned() else {
        write_diagnostic(format_args!("calendar: unavailable: no application store"));
        return;
    };
    let data_dir = data_dir.to_path_buf();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The saved accounts and the event cache are read on a blocking thread, so
        // startup never waits for them (T-416). Until the service is managed below,
        // every `calendar_*` command answers `unsupported`.
        let built = tokio::task::spawn_blocking(move || {
            let persistent = Arc::new(StoreCalendar::new(
                store,
                Some(data_dir.join("calendar.json")),
            ));
            let built = ReqwestClient::new().and_then(|http| {
                CalendarService::with_cache(
                    Arc::new(http),
                    persistent.clone(),
                    Arc::new(VaultSecrets),
                    persistent,
                    zephium_calendar::service::system_clock(),
                )
                .map(|service| service.with_oauth(crate::oauth::token_manager()))
            });
            built.inspect(|service| {
                service.warm();
            })
        })
        .await;
        let service = match built {
            Ok(Ok(service)) => Arc::new(service),
            Ok(Err(error)) => {
                write_diagnostic(format_args!("calendar: unavailable: {error}"));
                return;
            }
            Err(_) => {
                write_diagnostic(format_args!("calendar: unavailable: startup task ended"));
                return;
            }
        };
        app.manage(CalendarState(service.clone()));
        spawn_reminders(app.clone(), service.clone());
        if wait_or_shutdown(&app, std::time::Duration::from_secs(8)).await {
            return;
        }
        loop {
            if !enabled() {
                // Off: no sync; look again soon so switching it on restarts it.
                if wait_or_shutdown(&app, DISABLED_POLL).await {
                    return;
                }
                continue;
            }
            apply_time_zone();
            let report = service.sync_due().await;
            if shutdown_started(&app) {
                return;
            }
            if !report.outcomes.is_empty() {
                changed(&app);
            }
            if wait_or_shutdown(&app, REFRESH_EVERY).await {
                return;
            }
        }
    });
}

/// Runs the reminder scheduler: a pass now and then one at each next
/// reminder, at least once a minute, and at once when calendars change.
fn spawn_reminders(app: tauri::AppHandle, service: Arc<CalendarService>) {
    tauri::async_runtime::spawn(async move {
        let mut ledger = Ledger::load(app_setting(LEDGER_SETTING).as_deref());
        let seen = REPLAN.load(Ordering::Acquire);
        if wait_for_replan(&app, REMINDER_START_DELAY, seen).await {
            return;
        }
        loop {
            let seen = REPLAN.load(Ordering::Acquire);
            let now = Timestamp::now();
            let plan = reminder_pass(&app, &service, &mut ledger, now);
            if shutdown_started(&app) {
                return;
            }
            let snoozed = next_snoozed()
                .and_then(|at| std::time::Duration::try_from(at.duration_since(now)).ok());
            let wait = snoozed.map_or(Ledger::wait_after(&plan, now), |until| {
                Ledger::wait_after(&plan, now).min(until.max(std::time::Duration::from_secs(1)))
            });
            if wait_for_replan(&app, wait, seen).await {
                return;
            }
        }
    });
}

/// One scheduler pass at `now`: reads the two settings, finds the reminders,
/// shows the due ones and saves the ledger when it is due. The result says
/// what was shown and when to look again.
fn reminder_pass(
    app: &tauri::AppHandle,
    service: &CalendarService,
    ledger: &mut Ledger,
    now: Timestamp,
) -> Plan {
    apply_time_zone();
    let enabled = enabled() && app_setting(REMINDERS_SETTING).as_deref() != Some("false");
    let default = app_setting(DEFAULT_REMINDER_SETTING)
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|minutes| DEFAULT_CHOICES.contains(minutes));
    let found = if enabled {
        service.reminders(now, default)
    } else {
        Vec::new()
    };
    let plan = ledger.pass(now, &found);
    if let Some(saved) = ledger.save_if_due(now, &plan) {
        if let Some(store) = crate::APP_STORE.get() {
            store.set_app_setting(LEDGER_SETTING.into(), saved);
        }
    }
    // A snoozed reminder is dropped while reminders are off.
    let snoozed = take_snoozed(now);
    if enabled && !snoozed.is_empty() {
        let format = reminder_time_format(app);
        for reminder in &snoozed {
            show_reminder(reminder, now, format);
        }
    }
    if enabled && !plan.due.is_empty() {
        let format = reminder_time_format(app);
        for reminder in &plan.due {
            show_reminder(reminder, now, format);
        }
        if plan.missed > 0 {
            let title = crate::menu_text::message("calendar_reminders_title", "Calendar reminders");
            let body = crate::menu_text::message(
                "calendar_reminders_missed",
                "{count} calendar reminders were missed.",
            )
            .replace("{count}", &plan.missed.to_string());
            crate::focus_alerts::calendar_reminder(
                "missed",
                &title,
                &body,
                Arc::new(|app: &tauri::AppHandle| open_from_toast(app, None)),
                None,
                None,
                None,
            );
        }
    }
    plan
}

/// The time format of reminder toasts: the `ui.time-format` setting (an
/// unknown value counts as System), with System made definite by the
/// operating system's own 12 or 24 hour clock, read through the main window.
fn reminder_time_format(app: &tauri::AppHandle) -> TimeFormat {
    let chosen = TimeFormat::from_setting(app_setting(TIME_FORMAT_SETTING).as_deref());
    if chosen != TimeFormat::System {
        return chosen;
    }
    let system_24h = app
        .get_webview_window(MAIN_LABEL)
        .and_then(crate::system_time::system_clock_24h);
    chosen.resolve(system_24h)
}

/// The toast for one reminder: the event's title, then its start time and,
/// when short, its location. Nothing else of the event is shown.
fn show_reminder(reminder: &Reminder, now: Timestamp, format: TimeFormat) {
    let title = if reminder.title.trim().is_empty() {
        crate::menu_text::message("calendar_reminder_untitled", "Untitled event")
    } else {
        reminder.title.clone()
    };
    let when = if reminder.all_day {
        crate::menu_text::message("calendar_reminder_all_day", "All day")
    } else {
        reminders::start_label(reminder.start, now, format)
    };
    let location = reminder.location.trim();
    let body = if !location.is_empty() && location.chars().count() <= LOCATION_MAX {
        format!("{when}, {location}")
    } else {
        when
    };
    let request = CalendarOpenRequestV1 {
        calendar_id: reminder.calendar_id.clone(),
        uid: reminder.uid.clone(),
        at: reminder.at.clone(),
    };
    let join = join_target(reminder).map(|url| {
        let url = url.to_owned();
        crate::focus_alerts::ToastAction {
            label: crate::menu_text::message("calendar_join", "Join"),
            on_click: Arc::new(move |app: &tauri::AppHandle| join_from_toast(app, &url)),
            quiet: false,
        }
    });
    let again = reminder.clone();
    let snooze = crate::focus_alerts::ToastSnooze {
        label: crate::menu_text::message("calendar_snooze", "Snooze"),
        choices: SNOOZE_CHOICES
            .iter()
            .map(|&minutes| (minutes, snooze_label(minutes)))
            .collect(),
        default: SNOOZE_CHOICES[1],
        on_snooze: Arc::new(move |app: &tauri::AppHandle, minutes| {
            if !shutdown_started(app) && enabled() {
                snooze_reminder(again.clone(), minutes, Timestamp::now());
            }
        }),
    };
    crate::focus_alerts::calendar_reminder(
        &reminder.key,
        &title,
        &body,
        Arc::new(move |app: &tauri::AppHandle| open_from_toast(app, Some(request.clone()))),
        join,
        Some(crate::menu_text::message("calendar_toast_open", "Open")),
        Some(snooze),
    );
}

/// The label of one snooze choice in the interface language.
fn snooze_label(minutes: u32) -> String {
    if minutes == 60 {
        crate::menu_text::message("calendar_snooze_hour", "1 hour")
    } else {
        crate::menu_text::message("calendar_snooze_minutes", "{count} minutes")
            .replace("{count}", &minutes.to_string())
    }
}

/// The meeting address a reminder's Join button opens: the reminder's own
/// `https` link, re-checked and bounded here. The address stays inside the
/// button's handler; the toast text never shows it.
fn join_target(reminder: &Reminder) -> Option<&str> {
    reminder.meeting_url.as_deref().filter(|url| {
        url.len() <= reminders::MAX_MEETING_URL_BYTES
            && url.starts_with("https://")
            && !url.chars().any(char::is_control)
    })
}

/// A reminder's Join button was clicked. A click after shutdown began, or
/// while Calendar is off, does nothing. Zephium is already in front (the
/// click handler brings it forward); the meeting address goes through the
/// same routing as Calendar's own Join button, so a Teams meeting reuses the
/// Teams Essential and never replaces a call in progress.
pub(crate) fn join_from_toast(app: &tauri::AppHandle, url: &str) {
    if shutdown_started(app) || !enabled() {
        return;
    }
    if let Some(shell) = app.try_state::<Handle>() {
        let _ = crate::dispatch_operation(app, &shell, Command::OpenMeetingUrl(url.to_owned()));
    }
}

/// Sleeps up to `wait`, returning early when calendars changed since `seen`.
/// `true` when shutdown began meanwhile.
async fn wait_for_replan(app: &tauri::AppHandle, wait: std::time::Duration, seen: u64) -> bool {
    let mut waited = std::time::Duration::ZERO;
    while waited < wait {
        if shutdown_started(app) {
            return true;
        }
        if REPLAN.load(Ordering::Acquire) != seen {
            return false;
        }
        let step = SHUTDOWN_POLL.min(wait - waited);
        tokio::time::sleep(step).await;
        waited += step;
    }
    shutdown_started(app)
}

/// Sleeps for `duration`; `true` when shutdown began meanwhile.
async fn wait_or_shutdown(app: &tauri::AppHandle, duration: std::time::Duration) -> bool {
    wait_unless(duration, || shutdown_started(app)).await
}

/// Waits up to `duration`, looking at `stopped` every step. True when it was
/// stopped first. Shared with Mail's start-up delay (T-416).
pub(crate) async fn wait_unless(duration: std::time::Duration, stopped: impl Fn() -> bool) -> bool {
    let mut waited = std::time::Duration::ZERO;
    while waited < duration {
        if stopped() {
            return true;
        }
        let step = SHUTDOWN_POLL.min(duration - waited);
        tokio::time::sleep(step).await;
        waited += step;
    }
    stopped()
}

fn service(
    app: &tauri::AppHandle,
    caller: &WebviewWindow,
    command: &str,
) -> Result<Arc<CalendarService>, CalendarError> {
    service_for(app, caller, command, CallerPolicy::Main)
}

/// Fork (T-818): the calendar service for the commands an invitation card in
/// a mail message needs (read the calendars, parse, answer, apply). A
/// popped-out mail window (T-714) shows the same card as the main window, so
/// these also take that window; every other calendar command stays main-only.
fn invitation_service(
    app: &tauri::AppHandle,
    caller: &WebviewWindow,
    command: &str,
) -> Result<Arc<CalendarService>, CalendarError> {
    service_for(app, caller, command, CallerPolicy::MainOrMail)
}

fn service_for(
    app: &tauri::AppHandle,
    caller: &WebviewWindow,
    command: &str,
    policy: CallerPolicy,
) -> Result<Arc<CalendarService>, CalendarError> {
    if !authorize(caller, policy, command) {
        return Err(CalendarError::Forbidden);
    }
    if !enabled() {
        return Err(CalendarError::Unsupported);
    }
    apply_time_zone();
    app.try_state::<CalendarState>()
        .map(|state| state.0.clone())
        .ok_or(CalendarError::Unsupported)
}

/// Calendar is on, for the Ask tool adapters (T-563, T-586).
#[cfg(feature = "work-product")]
pub(crate) fn ask_enabled() -> bool {
    enabled()
}

/// The calendar service for the Ask tool adapters: the same switch and time
/// zone rule as every `calendar_*` command, without a caller window.
#[cfg(feature = "work-product")]
pub(crate) fn ask_service(app: &tauri::AppHandle) -> Result<Arc<CalendarService>, CalendarError> {
    if !enabled() {
        return Err(CalendarError::Unsupported);
    }
    apply_time_zone();
    app.try_state::<CalendarState>()
        .map(|state| state.0.clone())
        .ok_or(CalendarError::Unsupported)
}

/// After an Ask tool changed an event: re-plans reminders and tells the frame.
#[cfg(feature = "work-product")]
pub(crate) fn ask_changed(app: &tauri::AppHandle) {
    changed(app);
}

/// Finds the CalDAV login address for an email address or URL.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_discover(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    email_or_url: String,
) -> Result<CalendarDiscoveryV1, CalendarError> {
    service(&app, &caller, "calendar_discover")?
        .discover(&email_or_url)
        .await
}

/// Signs in to a CalDAV server and records the account; calendars load in the
/// background and `zephium:calendar-changed` follows.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_add_account(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    server_url: String,
    username: String,
    password: String,
    name: Option<String>,
) -> Result<CalendarAccountV1, CalendarError> {
    let service = service(&app, &caller, "calendar_add_account")?;
    let account = service
        .add_account(
            &server_url,
            &username,
            Secret::new(password),
            name.as_deref(),
        )
        .await?;
    changed(&app);
    tauri::async_runtime::spawn(async move {
        service.sync_all().await;
        changed(&app);
    });
    Ok(account)
}

/// Replaces the password of a CalDAV account (T-779). The server must
/// accept it before it replaces the one in the OS vault; the account, its
/// calendars and their stored events stay. Events load again in the
/// background and `zephium:calendar-changed` follows. The password is never
/// logged.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_update_caldav_password(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    account: String,
    password: String,
) -> Result<CalendarAccountV1, CalendarError> {
    let service = service(&app, &caller, "calendar_update_caldav_password")?;
    let password = Secret::new(password);
    if !caldav_password_input_ok(&account, &password) {
        return Err(CalendarError::InvalidInput);
    }
    let account = service.update_caldav_password(&account, password).await?;
    changed(&app);
    tauri::async_runtime::spawn(async move {
        service.sync_all().await;
        changed(&app);
    });
    Ok(account)
}

/// An account id the vault takes and a password within bounds.
fn caldav_password_input_ok(account: &str, password: &Secret) -> bool {
    zephium_calendar::store::vault_target(account).is_ok()
        && !password.expose().is_empty()
        && password.expose().len() <= zephium_calendar::service::MAX_PASSWORD_BYTES
}

/// Adds a Google Calendar or Microsoft 365 account from a finished
/// `oauth_sign_in` (the grant handle it returned; the sign-in must have asked
/// for the calendar purpose). The handle is consumed: the refresh token goes
/// to the OS vault, the calendars are listed from the provider, events load
/// in the background and `zephium:calendar-changed` follows. A failure leaves
/// nothing behind; sign in again to retry.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_add_oauth_account(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    grant: String,
    name: Option<String>,
) -> Result<CalendarAccountV1, CalendarError> {
    let service = service(&app, &caller, "calendar_add_oauth_account")?;
    let grant = crate::oauth::take_grant_for(&grant, zephium_oauth::provider::Purpose::Calendar)
        .ok_or(CalendarError::InvalidInput)?;
    let account = service.add_oauth_account(&grant, name.as_deref()).await?;
    changed(&app);
    tauri::async_runtime::spawn(async move {
        service.sync_all().await;
        changed(&app);
    });
    Ok(account)
}

/// Signs a Google Calendar or Microsoft 365 account that exists in again
/// (T-779) from a finished `oauth_sign_in_again` (or `oauth_sign_in`) that
/// asked for the calendar purpose. The handle's calendar share is consumed;
/// a grant of another provider or another address is refused. Events load
/// again in the background and `zephium:calendar-changed` follows.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_sign_in_again(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    account: String,
    grant: String,
) -> Result<CalendarAccountV1, CalendarError> {
    let service = service(&app, &caller, "calendar_sign_in_again")?;
    let grant = crate::oauth::take_grant_for(&grant, zephium_oauth::provider::Purpose::Calendar)
        .ok_or(CalendarError::InvalidInput)?;
    let account = service.sign_in_again(&account, &grant).await?;
    changed(&app);
    tauri::async_runtime::spawn(async move {
        service.sync_all().await;
        changed(&app);
    });
    Ok(account)
}

/// The accounts whose server refused the sign-in on the last refresh or
/// change (T-779): they need a new sign-in. Ids only.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_sign_in_failed(
    caller: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<Vec<String>, CalendarError> {
    Ok(service(&app, &caller, "calendar_sign_in_failed")?.sign_in_failed())
}

/// Adds a read-only calendar from an `https://` or `webcal://` address.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_add_subscription(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    url: String,
    name: String,
) -> Result<CalendarAccountV1, CalendarError> {
    let account = service(&app, &caller, "calendar_add_subscription")?
        .add_subscription(&url, &name)
        .await?;
    changed(&app);
    Ok(account)
}

/// Accounts and subscriptions (no secrets).
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_accounts(
    caller: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<Vec<CalendarAccountV1>, CalendarError> {
    Ok(invitation_service(&app, &caller, "calendar_accounts")?.accounts())
}

/// Removes an account with its calendars, cached events and saved password.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_remove_account(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    account: String,
) -> Result<(), CalendarError> {
    service(&app, &caller, "calendar_remove_account")?
        .remove_account_and_session(&account)
        .await?;
    changed(&app);
    Ok(())
}

/// All calendars with colour, read-only and visibility flags.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_calendars(
    caller: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<Vec<CalendarV1>, CalendarError> {
    let mut calendars = invitation_service(&app, &caller, "calendar_calendars")?.calendars();
    display::apply_calendars(&mut calendars);
    Ok(calendars)
}

/// Shows or hides a calendar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_set_visible(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    visible: bool,
) -> Result<(), CalendarError> {
    service(&app, &caller, "calendar_set_visible")?.set_visible(&calendar, visible)?;
    changed(&app);
    Ok(())
}

/// Runs a blocking event read off the async runtime; a panicked or
/// cancelled job answers `Storage`.
async fn run_blocking_events<F, T>(job: F) -> Result<T, CalendarError>
where
    F: FnOnce() -> Result<T, CalendarError> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|_| CalendarError::Storage)?
}

/// Occurrences overlapping `[from, to)` (RFC 3339 instants) in visible
/// calendars, bounded in count and range.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_events(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    from: String,
    to: String,
) -> Result<CalendarEventsV1, CalendarError> {
    let started = std::time::Instant::now();
    let svc = service(&app, &caller, "calendar_events")?;
    let from = parse_instant(&from)?;
    let to = parse_instant(&to)?;
    let outcome = run_blocking_events(move || svc.events(from, to))
        .await
        .map(|mut events| {
            display::apply_events(&mut events);
            events
        });
    write_diagnostic(format_args!(
        "calendar: command=events ok={} ms={}",
        outcome.is_ok(),
        started.elapsed().as_millis()
    ));
    outcome
}

/// Events in visible calendars whose title, notes, place or people contain
/// `query`, each at its next (or latest) occurrence, at most 50 (T-717).
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_search(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    query: String,
) -> Result<CalendarEventsV1, CalendarError> {
    let started = std::time::Instant::now();
    let svc = service(&app, &caller, "calendar_search")?;
    if query.len() > 4 * zephium_calendar::service::MAX_SEARCH_CHARS {
        return Err(CalendarError::InvalidInput);
    }
    let outcome = run_blocking_events(move || svc.search(&query, Timestamp::now()))
        .await
        .map(|mut events| {
            display::apply_events(&mut events);
            events
        });
    // The words searched for are never written down; only the outcome and time.
    write_diagnostic(format_args!(
        "calendar: command=search ok={} ms={}",
        outcome.is_ok(),
        started.elapsed().as_millis()
    ));
    outcome
}

/// Creates an event in a writable calendar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_create_event(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    draft: CalendarEventDraftV1,
) -> Result<CalendarEventRefV1, CalendarError> {
    let created = service(&app, &caller, "calendar_create_event")?
        .create_event(&calendar, &draft)
        .await?;
    changed(&app);
    Ok(created)
}

/// Changes an event. A concurrent server change answers `conflict`; run
/// `calendar_sync` and retry.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_update_event(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    uid: String,
    draft: CalendarEventDraftV1,
) -> Result<CalendarEventRefV1, CalendarError> {
    let updated = service(&app, &caller, "calendar_update_event")?
        .update_event(&calendar, &uid, &draft)
        .await?;
    changed(&app);
    Ok(updated)
}

/// Changes one occurrence of a recurring event (RECURRENCE-ID override).
/// `recurrence_id` is the occurrence's `recurrence_id` as
/// `calendar_events` lists it; the draft's `rrule` is ignored.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_update_occurrence(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    uid: String,
    recurrence_id: String,
    draft: CalendarEventDraftV1,
) -> Result<CalendarEventRefV1, CalendarError> {
    let updated = service(&app, &caller, "calendar_update_occurrence")?
        .update_occurrence(&calendar, &uid, &recurrence_id, &draft)
        .await?;
    changed(&app);
    Ok(updated)
}

/// Deletes one occurrence of a recurring event (EXDATE on the series).
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_delete_occurrence(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    uid: String,
    recurrence_id: String,
) -> Result<(), CalendarError> {
    service(&app, &caller, "calendar_delete_occurrence")?
        .delete_occurrence(&calendar, &uid, &recurrence_id)
        .await?;
    changed(&app);
    Ok(())
}

/// Deletes an event (the whole series when it repeats).
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_delete_event(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    calendar: String,
    uid: String,
) -> Result<(), CalendarError> {
    service(&app, &caller, "calendar_delete_event")?
        .delete_event(&calendar, &uid)
        .await?;
    changed(&app);
    Ok(())
}

/// Refreshes every calendar now.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_sync(
    caller: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<CalendarSyncReportV1, CalendarError> {
    let report = service(&app, &caller, "calendar_sync")?.sync_all().await;
    changed(&app);
    Ok(report)
}

// -- meeting invitations (T-0045) ------------------------------------------------

/// Parsed invitations kept for the follow-up commands, newest last.
const INVITATIONS_MAX: usize = 64;
/// Largest base64 text `calendar_invitation_parse` accepts (about 1 MiB of
/// bytes).
const INVITATION_B64_MAX: usize = zephium_calendar::invite::MAX_INVITATION_BYTES / 3 * 4 + 8;
/// Settings: `calendar.invitation_decline` (`keep` keeps a declined event,
/// `remove` deletes it) and `calendar.invitation_cancel` (`mark` keeps a
/// cancelled event marked cancelled, `remove` deletes it). An unset or
/// unknown value keeps the event, as Settings shows by default: only an
/// explicit `remove` deletes.
const DECLINE_SETTING: &str = "calendar.invitation_decline";
const CANCEL_SETTING: &str = "calendar.invitation_cancel";

fn decline_mode(setting: Option<&str>) -> DeclineMode {
    if setting == Some("remove") {
        DeclineMode::Remove
    } else {
        DeclineMode::KeepDeclined
    }
}

fn cancel_mode(setting: Option<&str>) -> CancelMode {
    if setting == Some("remove") {
        CancelMode::Remove
    } else {
        CancelMode::MarkCancelled
    }
}

struct KnownInvitation {
    id: String,
    invitation: Invitation,
    own: Vec<String>,
    /// The message From matched the ORGANIZER (request, cancel) or the
    /// replying attendee (reply); computed once, when the object was parsed.
    sender_verified: bool,
}

fn invitations() -> &'static std::sync::Mutex<std::collections::VecDeque<KnownInvitation>> {
    static TABLE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::VecDeque<KnownInvitation>>,
    > = std::sync::OnceLock::new();
    TABLE.get_or_init(Default::default)
}

fn remember_invitation(invitation: Invitation, own: Vec<String>, sender_verified: bool) -> String {
    // Unguessable and unique: 128 random bits plus a counter in case the
    // system source fails.
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    let id = format!(
        "inv-{}-{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let mut table = invitations()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    while table.len() >= INVITATIONS_MAX {
        table.pop_front();
    }
    table.push_back(KnownInvitation {
        id: id.clone(),
        invitation,
        own,
        sender_verified,
    });
    id
}

/// The invitation behind `id`. Refuses (`forbidden`) one whose message sender
/// did not match, so a spoofed From never changes the calendar.
fn known_invitation(id: &str) -> Result<(Invitation, Vec<String>), CalendarError> {
    let (invitation, own, verified) = invitations()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|item| item.id == id)
        .map(|item| {
            (
                item.invitation.clone(),
                item.own.clone(),
                item.sender_verified,
            )
        })
        .ok_or(CalendarError::NotFound)?;
    if verified {
        Ok((invitation, own))
    } else {
        Err(CalendarError::Forbidden)
    }
}

/// The text of the plain appointment file behind `id` (T-1596). Its sender is
/// not checked: the import drops organizer and guests and runs only when the
/// person asks. An invitation is refused, so this never goes around
/// [`known_invitation`].
fn known_appointment(id: &str) -> Result<Arc<str>, CalendarError> {
    let table = invitations()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let item = table
        .iter()
        .find(|item| item.id == id)
        .ok_or(CalendarError::NotFound)?;
    if item.invitation.method == invite::ItipMethod::Publish {
        Ok(item.invitation.source.clone())
    } else {
        Err(CalendarError::Forbidden)
    }
}

/// Looks up a parsed invitation for Ask Zephium tools (sender already verified).
pub(crate) fn ask_known_invitation(id: &str) -> Result<(Invitation, Vec<String>), CalendarError> {
    known_invitation(id)
}

/// Reads the configured invitation-decline mode for Ask Zephium tools.
pub(crate) fn ask_decline_mode() -> DeclineMode {
    decline_mode(app_setting(DECLINE_SETTING).as_deref())
}

/// Reads an iTIP object (`text/calendar` part or `.ics` attachment, base64)
/// and describes it: the event, the attendees with their status, the user's
/// own entry (matched against `own_addresses`), the stored copy and a
/// suggested calendar. The result's `id` is the handle for the other
/// `calendar_invitation_*` commands (kept for the last 64 invitations).
/// `from_addresses` are the message From address(es): the sender must be the
/// ORGANIZER (request, cancel) or the replying attendee (reply), otherwise the
/// other commands refuse this invitation with `forbidden`. Fork (T-749):
/// `message`, the stored message the bytes came from, lets a Google group
/// calendar invitation be believed by its `google.com` DKIM signature
/// instead (`mail::dkim::google_vouches`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_invitation_parse(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    bytes_b64: String,
    own_addresses: Vec<String>,
    from_addresses: Vec<String>,
    message: Option<crate::mail::dkim::CalendarInvitationMessageV1>,
) -> Result<CalendarInvitationV1, CalendarError> {
    use base64::Engine;
    let service = invitation_service(&app, &caller, "calendar_invitation_parse")?;
    if bytes_b64.len() > INVITATION_B64_MAX {
        log_unread_invitation("too_large");
        return Err(CalendarError::TooLarge);
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(bytes_b64.trim())
        .map_err(|_| {
            log_unread_invitation("bad_base64");
            CalendarError::InvalidInput
        })?;
    parse_invitation(
        &service,
        &bytes,
        own_addresses,
        &from_addresses,
        message.as_ref(),
    )
    .await
}

/// Why an invitation could not be read, as a closed word (T-1596).
fn log_unread_invitation(reason: &'static str) {
    write_diagnostic(format_args!(
        "calendar: command=invitation_parse ok=false reason={reason}"
    ));
}

/// What `calendar_invitation_parse` does after its gate, for the command and
/// the AI apps' `mail_invitation` (T-1173): parse, check the sender, describe
/// and remember.
pub(crate) async fn parse_invitation(
    service: &CalendarService,
    bytes: &[u8],
    own_addresses: Vec<String>,
    from_addresses: &[String],
    message: Option<&crate::mail::dkim::CalendarInvitationMessageV1>,
) -> Result<CalendarInvitationV1, CalendarError> {
    let invitation = invite::parse(bytes).inspect_err(|error| {
        log_unread_invitation(invite::failure_word(bytes, *error));
    })?;
    let own: Vec<String> = own_addresses
        .into_iter()
        .take(invite::MAX_OWN_ADDRESSES)
        .collect();
    let mut sender_verified = invitation.sender_matches(from_addresses);
    let plain = invitation.method == invite::ItipMethod::Publish;
    if let (false, false, Some(message)) = (plain, sender_verified, message) {
        sender_verified = crate::mail::dkim::google_vouches(&invitation, &own, message).await;
    }
    let mut described = service.describe_invitation(&invitation, &own);
    described.sender_verified = sender_verified;
    described.id = remember_invitation(invitation, own, sender_verified);
    Ok(described)
}

/// Answers a REQUEST: applies the answer to `calendar` (accept and tentative
/// store or update the event, decline removes an earlier copy or keeps it as
/// declined, per `calendar.invitation_decline`) and returns the iTIP REPLY
/// for the mail side to send. Nothing is sent from here. `calendar` defaults
/// to the suggested one; accept and tentative need one.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_invitation_respond(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    invitation_id: String,
    response: Response,
    calendar: Option<String>,
) -> Result<CalendarItipReplyV1, CalendarError> {
    let service = invitation_service(&app, &caller, "calendar_invitation_respond")?;
    let (invitation, own) = known_invitation(&invitation_id)?;
    let calendar = match calendar {
        Some(id) => Some(id),
        None => {
            service
                .describe_invitation(&invitation, &own)
                .suggested_calendar
        }
    };
    let decline = decline_mode(app_setting(DECLINE_SETTING).as_deref());
    let outcome = service
        .respond_invitation(&invitation, &own, response, calendar.as_deref(), decline)
        .await;
    // Only closed facts: the answer, whether a calendar was chosen, the
    // outcome or the error kind (T-748). No addresses, ids or event text.
    write_diagnostic(format_args!(
        "calendar: command=invitation_respond response={response:?} calendar={} {}",
        calendar.is_some(),
        match &outcome {
            Ok(reply) => format!("ok=true action={:?}", reply.calendar_action),
            Err(error) => format!("ok=false error={error:?}"),
        }
    ));
    let reply = outcome?;
    if reply.calendar_action != CalendarInvitationActionV1::None {
        changed(&app);
    }
    Ok(reply)
}

/// Applies a CANCEL: deletes the stored event (or one instance), or keeps it
/// marked cancelled when `calendar.invitation_cancel` is `mark`. Only copies
/// from the same organizer are touched; `not_found` when there is none.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_invitation_apply_cancel(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    invitation_id: String,
) -> Result<CalendarInvitationActionV1, CalendarError> {
    let service = invitation_service(&app, &caller, "calendar_invitation_apply_cancel")?;
    let (invitation, _) = known_invitation(&invitation_id)?;
    let mode = cancel_mode(app_setting(CANCEL_SETTING).as_deref());
    let action = service.apply_cancel(&invitation, mode).await?;
    if action != CalendarInvitationActionV1::None {
        changed(&app);
    }
    Ok(action)
}

/// Applies an attendee's REPLY to the stored event the user organizes: the
/// attendee's status is updated. `not_found` when the user does not organize
/// a stored event with that UID.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_invitation_apply_reply(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    invitation_id: String,
) -> Result<CalendarInvitationActionV1, CalendarError> {
    let service = invitation_service(&app, &caller, "calendar_invitation_apply_reply")?;
    let (invitation, own) = known_invitation(&invitation_id)?;
    let action = service.apply_reply(&invitation, &own).await?;
    if action != CalendarInvitationActionV1::None {
        changed(&app);
    }
    Ok(action)
}

/// Fork (T-1596): adds the events of a plain appointment file, read before by
/// `calendar_invitation_parse`, to `calendar` with the `.ics` import. Nobody
/// is invited or answered. An invitation is `forbidden`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_invitation_import(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    invitation_id: String,
    calendar: String,
) -> Result<zephium_calendar::api::CalendarImportV1, CalendarError> {
    let service = invitation_service(&app, &caller, "calendar_invitation_import")?;
    let text = known_appointment(&invitation_id)?;
    let outcome = files::import_text(&app, &service, &calendar, &text).await;
    write_diagnostic(format_args!(
        "calendar: command=invitation_import {}",
        match &outcome {
            Ok(done) => format!("ok=true added={} skipped={}", done.added, done.skipped),
            Err(error) => format!("ok=false error={error:?}"),
        }
    ));
    outcome
}

/// Takes the pending open request from a clicked reminder toast, if one is
/// still fresh.
#[tauri::command]
#[specta::specta]
pub(crate) fn calendar_take_open_request(
    caller: WebviewWindow,
) -> Result<Option<CalendarOpenRequestV1>, CalendarError> {
    if !authorize(&caller, CallerPolicy::Main, "calendar_take_open_request") {
        return Err(CalendarError::Forbidden);
    }
    if !enabled() {
        return Err(CalendarError::Unsupported);
    }
    Ok(take_open(&OPEN_REQUEST, std::time::Instant::now()))
}

#[derive(Clone, Debug, serde::Serialize, specta::Type)]
pub(crate) struct CalendarLocationSuggestionV1 {
    pub name: String,
    pub label: String,
}

#[derive(Clone, Debug, serde::Serialize, specta::Type)]
pub(crate) struct CalendarHolidayV1 {
    /// ISO date `YYYY-MM-DD`.
    pub date: String,
    pub name: String,
}

/// Searches OpenStreetMap (Photon) for place/address autocomplete suggestions.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_search_locations(
    caller: WebviewWindow,
    query: String,
) -> Result<Vec<CalendarLocationSuggestionV1>, CalendarError> {
    if !authorize(&caller, CallerPolicy::Main, "calendar_search_locations") {
        return Err(CalendarError::Forbidden);
    }
    if !enabled() {
        return Err(CalendarError::Unsupported);
    }
    let trimmed = query.trim();
    if trimmed.chars().count() < 2 || trimmed.len() > 200 {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .user_agent("Zephium/1.0")
        .build()
        .map_err(|_| CalendarError::Network)?;
    let url = reqwest::Url::parse_with_params(
        "https://photon.komoot.io/api/",
        &[("limit", "5"), ("q", trimmed)],
    )
    .map_err(|_| CalendarError::InvalidInput)?;
    let Ok(response) = client.get(url).send().await else {
        return Ok(Vec::new());
    };
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let Ok(bytes) = response.bytes().await else {
        return Ok(Vec::new());
    };
    if bytes.len() > 64 * 1024 {
        return Ok(Vec::new());
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return Ok(Vec::new());
    };
    let Some(features) = json.get("features").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for feature in features.iter().take(5) {
        let Some(props) = feature.get("properties") else {
            continue;
        };
        let get = |k: &str| {
            props
                .get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let name = get("name");
        let street = match (get("street"), get("housenumber")) {
            (Some(s), Some(n)) => Some(format!("{s} {n}")),
            (Some(s), None) => Some(s.to_owned()),
            _ => None,
        };
        let city = get("city")
            .or_else(|| get("town"))
            .or_else(|| get("village"));
        let country = get("country");
        let mut parts: Vec<String> = Vec::new();
        if let Some(n) = name {
            parts.push(n.to_owned());
        }
        if let Some(st) = street {
            if !parts.iter().any(|p| p == &st) {
                parts.push(st);
            }
        }
        if let Some(c) = city {
            if !parts.iter().any(|p| p == c) {
                parts.push(c.to_owned());
            }
        }
        if let Some(co) = country {
            if !parts.iter().any(|p| p == co) {
                parts.push(co.to_owned());
            }
        }
        if parts.is_empty() {
            continue;
        }
        let label = parts.join(", ");
        let short = name.map(str::to_owned).unwrap_or_else(|| label.clone());
        if !out
            .iter()
            .any(|item: &CalendarLocationSuggestionV1| item.label == label)
        {
            out.push(CalendarLocationSuggestionV1 { name: short, label });
        }
    }
    Ok(out)
}

type HolidayCacheMap = std::collections::HashMap<(String, i32), Vec<CalendarHolidayV1>>;

static HOLIDAY_CACHE: std::sync::OnceLock<std::sync::Mutex<HolidayCacheMap>> =
    std::sync::OnceLock::new();

/// Fetches official statutory (`Public`) non-working holidays for `country` (ISO-3166-1 alpha-2)
/// and `year`, ignoring non-working observances, cached in memory.
#[tauri::command]
#[specta::specta]
pub(crate) async fn calendar_public_holidays(
    caller: WebviewWindow,
    country: String,
    year: i32,
) -> Result<Vec<CalendarHolidayV1>, CalendarError> {
    if !authorize(&caller, CallerPolicy::Main, "calendar_public_holidays") {
        return Err(CalendarError::Forbidden);
    }
    public_holidays(&country, year).await
}

/// The work of [`calendar_public_holidays`], also used by the Ask tool.
pub(crate) async fn public_holidays(
    country: &str,
    year: i32,
) -> Result<Vec<CalendarHolidayV1>, CalendarError> {
    if !enabled() {
        return Err(CalendarError::Unsupported);
    }
    let code = country.trim().to_ascii_uppercase();
    if code.len() != 2
        || !code.bytes().all(|b| b.is_ascii_uppercase())
        || !(1970..=2100).contains(&year)
    {
        return Ok(Vec::new());
    }
    let cache =
        HOLIDAY_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&(code.clone(), year)) {
            return Ok(hit.clone());
        }
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .user_agent("Zephium/1.0")
        .build()
        .map_err(|_| CalendarError::Network)?;
    let url = format!("https://date.nager.at/api/v3/PublicHolidays/{year}/{code}");
    let Ok(response) = client.get(&url).send().await else {
        return Ok(Vec::new());
    };
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let Ok(bytes) = response.bytes().await else {
        return Ok(Vec::new());
    };
    if bytes.len() > 256 * 1024 {
        return Ok(Vec::new());
    }
    let Ok(items) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) else {
        return Ok(Vec::new());
    };
    let mut holidays = Vec::new();
    for item in items {
        let is_public = item
            .get("types")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| arr.iter().any(|t| t.as_str() == Some("Public")));
        if !is_public {
            continue;
        }
        let Some(date) = item.get("date").and_then(|v| v.as_str()) else {
            continue;
        };
        let name = item
            .get("localName")
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Holiday");
        holidays.push(CalendarHolidayV1 {
            date: date.to_owned(),
            name: name.to_owned(),
        });
    }
    if let Ok(mut guard) = cache.lock() {
        if guard.len() < 64 {
            guard.insert((code, year), holidays.clone());
        }
    }
    Ok(holidays)
}

#[cfg(test)]
mod invitation_tests {
    use super::*;

    fn sample(uid: &str) -> Invitation {
        let text = format!(
            "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:{uid}\r\n\
             DTSTART:20260121T090000Z\r\nORGANIZER:mailto:o@example.com\r\n\
             ATTENDEE:mailto:a@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        invite::parse(text.as_bytes()).expect("parses")
    }

    #[test]
    fn table_is_bounded_and_ids_are_opaque() {
        let first = remember_invitation(sample("first"), vec!["a@example.com".to_owned()], true);
        for index in 0..INVITATIONS_MAX {
            remember_invitation(sample(&format!("u{index}")), Vec::new(), true);
        }
        assert_eq!(
            known_invitation(&first).err(),
            Some(CalendarError::NotFound)
        );
        let last = remember_invitation(sample("last"), vec!["a@example.com".to_owned()], true);
        assert!(last.starts_with("inv-"));
        let (invitation, own) = known_invitation(&last).expect("known");
        assert_eq!(invitation.uid, "last");
        assert_eq!(own, ["a@example.com"]);
        assert_eq!(
            known_invitation("inv-unknown").err(),
            Some(CalendarError::NotFound)
        );
    }

    #[test]
    fn an_unset_setting_keeps_the_event_and_only_remove_deletes() {
        // Settings shows `keep` and `mark` until the person chooses otherwise,
        // and stores nothing for a default.
        assert_eq!(decline_mode(None), DeclineMode::KeepDeclined);
        assert_eq!(decline_mode(Some("keep")), DeclineMode::KeepDeclined);
        assert_eq!(decline_mode(Some("garbage")), DeclineMode::KeepDeclined);
        assert_eq!(decline_mode(Some("remove")), DeclineMode::Remove);
        assert_eq!(cancel_mode(None), CancelMode::MarkCancelled);
        assert_eq!(cancel_mode(Some("mark")), CancelMode::MarkCancelled);
        assert_eq!(cancel_mode(Some("garbage")), CancelMode::MarkCancelled);
        assert_eq!(cancel_mode(Some("remove")), CancelMode::Remove);
    }

    #[test]
    fn the_calendar_switch_is_on_unless_explicitly_off() {
        assert!(is_enabled(None));
        assert!(is_enabled(Some("true")));
        assert!(is_enabled(Some("1")));
        assert!(is_enabled(Some("")));
        assert!(!is_enabled(Some("false")));
        assert!(!is_enabled(Some("0")));
        assert!(!is_enabled(Some("off")));
        assert!(!is_enabled(Some(" false ")));
    }

    #[test]
    fn a_spoofed_sender_makes_every_follow_up_command_refuse() {
        // The sample is a REQUEST from o@example.com.
        let spoofed = sample("spoofed");
        assert!(!spoofed.sender_matches(&["evil@example.net".to_owned()]));
        let id = remember_invitation(spoofed, Vec::new(), false);
        assert_eq!(known_invitation(&id).err(), Some(CalendarError::Forbidden));
        let genuine = sample("genuine");
        let verified = genuine.sender_matches(&["O@Example.com".to_owned()]);
        assert!(verified);
        let id = remember_invitation(genuine, Vec::new(), verified);
        assert!(known_invitation(&id).is_ok());
    }

    #[test]
    fn only_a_plain_appointment_can_be_imported_and_it_cannot_be_answered() {
        let text = "BEGIN:VCALENDAR\r\nMETHOD:PUBLISH\r\nBEGIN:VEVENT\r\nUID:plain\r\n\
                    DTSTART:20260121T090000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let plain = invite::parse(text.as_bytes()).expect("parses");
        let id = remember_invitation(plain, Vec::new(), false);
        assert_eq!(known_appointment(&id).as_deref(), Ok(text));
        assert_eq!(known_invitation(&id).err(), Some(CalendarError::Forbidden));
        let request = remember_invitation(sample("request"), Vec::new(), true);
        assert_eq!(
            known_appointment(&request).err(),
            Some(CalendarError::Forbidden)
        );
        assert_eq!(
            known_appointment("inv-unknown").err(),
            Some(CalendarError::NotFound)
        );
    }

    const _: () =
        assert!(INVITATION_B64_MAX >= zephium_calendar::invite::MAX_INVITATION_BYTES * 4 / 3);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_caldav_password_needs_a_vault_id_and_a_bounded_password() {
        let secret = |text: &str| Secret::new(text.to_owned());
        let limit = zephium_calendar::service::MAX_PASSWORD_BYTES;
        assert!(caldav_password_input_ok("abc123", &secret("hunter2")));
        assert!(caldav_password_input_ok(
            "abc123",
            &secret(&"x".repeat(limit))
        ));
        assert!(!caldav_password_input_ok("abc123", &secret("")));
        assert!(!caldav_password_input_ok(
            "abc123",
            &secret(&"x".repeat(limit + 1))
        ));
        assert!(!caldav_password_input_ok("", &secret("hunter2")));
        assert!(!caldav_password_input_ok("../other", &secret("hunter2")));
        assert!(!caldav_password_input_ok(
            &"a".repeat(65),
            &secret("hunter2")
        ));
    }

    fn reminder(key: &str) -> Reminder {
        Reminder {
            key: key.to_owned(),
            calendar_id: "c".into(),
            uid: "u".into(),
            at: "2026-01-13T10:00:00".into(),
            title: "Standup".into(),
            start: Timestamp::UNIX_EPOCH,
            all_day: false,
            location: String::new(),
            trigger: Timestamp::UNIX_EPOCH,
            meeting_url: None,
        }
    }

    /// One test, because the snoozed list is shared by the whole process.
    #[test]
    fn a_snoozed_reminder_comes_back_once_at_its_time_and_the_list_is_bounded() {
        let now = Timestamp::from_second(1_800_000_000).expect("time");
        let later = |minutes: i64| {
            now.checked_add(zephium_calendar::jiff::SignedDuration::from_mins(minutes))
                .expect("time")
        };
        assert!(!snooze_reminder(reminder("a"), 7, now));
        assert!(snooze_reminder(reminder("a"), 5, now));
        assert!(snooze_reminder(reminder("b"), 60, now));
        // Snoozing again replaces the earlier time.
        assert!(snooze_reminder(reminder("a"), 15, now));
        let keys = |list: Vec<Reminder>| -> Vec<String> {
            list.into_iter().map(|reminder| reminder.key).collect()
        };
        assert!(keys(take_snoozed(later(5))).is_empty());
        assert_eq!(next_snoozed(), Some(later(15)));
        assert_eq!(keys(take_snoozed(later(15))), ["a"]);
        assert!(keys(take_snoozed(later(15))).is_empty());
        assert_eq!(keys(take_snoozed(later(60))), ["b"]);
        assert_eq!(next_snoozed(), None);

        for index in 0..(MAX_SNOOZED + 8) {
            assert!(snooze_reminder(reminder(&format!("bound-{index}")), 5, now));
        }
        assert_eq!(take_snoozed(later(5)).len(), MAX_SNOOZED);
    }

    #[tokio::test]
    async fn a_wait_runs_its_full_time_unless_it_is_stopped() {
        let started = std::time::Instant::now();
        assert!(!wait_unless(std::time::Duration::from_millis(60), || false).await);
        assert!(started.elapsed() >= std::time::Duration::from_millis(60));
        // Already stopped: the wait ends before its first step.
        let stopped_at_once = std::time::Instant::now();
        assert!(wait_unless(std::time::Duration::from_secs(8), || true).await);
        assert!(stopped_at_once.elapsed() < std::time::Duration::from_secs(1));
    }

    #[tokio::test]
    async fn a_stop_during_the_start_delay_ends_the_wait() {
        // Shutdown arrives while the start-up delay runs: the wait reports it and
        // returns within one step, long before the delay is over.
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let raised = stop.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            raised.store(true, std::sync::atomic::Ordering::Release);
        });
        let started = std::time::Instant::now();
        let delay = std::time::Duration::from_secs(8);
        assert!(
            wait_unless(delay, || stop.load(std::sync::atomic::Ordering::Acquire)).await,
            "the wait reports the stop"
        );
        assert!(
            started.elapsed() < delay,
            "the delay did not run to its end"
        );
    }

    fn reminder_with(meeting_url: Option<&str>) -> Reminder {
        Reminder {
            key: "k".into(),
            calendar_id: "c".into(),
            uid: "u".into(),
            at: "2026-01-12T08:00:00Z".into(),
            title: "Standup".into(),
            start: Timestamp::UNIX_EPOCH,
            all_day: false,
            location: String::new(),
            trigger: Timestamp::UNIX_EPOCH,
            meeting_url: meeting_url.map(str::to_owned),
        }
    }

    #[test]
    fn a_join_button_needs_a_bounded_https_meeting_address() {
        let ok = "https://teams.microsoft.com/l/meetup-join/x";
        assert_eq!(join_target(&reminder_with(Some(ok))), Some(ok));
        assert_eq!(join_target(&reminder_with(None)), None);
        let long = format!("https://zoom.us/j/1?x={}", "a".repeat(3000));
        for bad in [
            "http://zoom.us/j/1",
            "msteams://teams.microsoft.com/l/meetup-join/x",
            "javascript:alert(1)",
            "https://zoom.us/j/1\n2",
            "",
            long.as_str(),
        ] {
            assert_eq!(join_target(&reminder_with(Some(bad))), None, "{bad:?}");
        }
    }

    #[test]
    fn an_open_request_is_taken_once_and_expires() {
        let slot = std::sync::Mutex::new(None);
        let now = std::time::Instant::now();
        let req = CalendarOpenRequestV1 {
            calendar_id: "work".into(),
            uid: "u1".into(),
            at: "2026-01-12T08:00:00Z".into(),
        };
        put_open(&slot, req.clone(), now);
        assert_eq!(take_open(&slot, now), Some(req.clone()));
        assert_eq!(take_open(&slot, now), None);

        put_open(&slot, req.clone(), now);
        assert_eq!(
            take_open(&slot, now + std::time::Duration::from_secs(61)),
            None
        );

        let too_long = CalendarOpenRequestV1 {
            calendar_id: "c".repeat(OPEN_FIELD_MAX + 1),
            uid: "u1".into(),
            at: "2026-01-12T08:00:00Z".into(),
        };
        put_open(&slot, too_long, now);
        assert_eq!(take_open(&slot, now), None);

        let empty_uid = CalendarOpenRequestV1 {
            calendar_id: "work".into(),
            uid: String::new(),
            at: "2026-01-12T08:00:00Z".into(),
        };
        put_open(&slot, empty_uid, now);
        assert_eq!(take_open(&slot, now), None);
    }

    #[tokio::test]
    async fn blocking_events_does_not_stall_async_runtime_and_catches_panics() {
        let slow = tokio::spawn(run_blocking_events(|| {
            std::thread::sleep(std::time::Duration::from_millis(120));
            Ok::<_, CalendarError>(42u32)
        }));
        let fast_started = std::time::Instant::now();
        tokio::task::yield_now().await;
        assert!(
            fast_started.elapsed() < std::time::Duration::from_millis(50),
            "async task was stalled by blocking events job"
        );
        assert_eq!(slow.await.unwrap(), Ok(42));

        let panicked = run_blocking_events(|| -> Result<u32, CalendarError> {
            panic!("boom");
        })
        .await;
        assert_eq!(panicked, Err(CalendarError::Storage));
    }
}
