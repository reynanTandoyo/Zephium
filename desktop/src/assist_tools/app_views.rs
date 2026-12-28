//! Views of the app for Ask Zephium and outside AI apps (`docs/fork-ai-tools.md`):
//! `app_open` shows the browse page or one full page (mail, calendar, work, notes,
//! tasks, history, downloads, settings), with the same `Command::ShowBrowserPage`
//! the `browser.*` commands send. A view of a feature switched off in Settings is
//! refused as disabled. Bookmarks are not offered: the shell has no `BrowserPage`
//! for them (the bookmarks panel is a frame event, `tool.bookmarks`).
//!
//! The same call can land on one thing inside a view, with the requests the app
//! already has: a day or an event of the calendar (the request a clicked
//! reminder stores), a note (the request the launcher sends) and a settings
//! section (the UI command the menus send). Nothing opens one mail: a mail
//! toast only shows the inboxes.
//!
//! `focus_timer` starts or stops a focus round with the `Command::Focus` the
//! Focus card sends (`focus_control`). Without a length the setting
//! `focus.minutes` counts, and the breaks are the setting `focus.breaks`.

use serde_json::{json, Value};
use tauri::Manager as _;
use zephium_app::{BrowserPage, Command};
use zephium_calendar::jiff::{civil::Date, Span};
use zephium_core::ids::ProfileId;
use zephium_core::notes::{NoteCall, NoteError, NoteResponse};
use zephium_ipc::FocusControl;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{feature_gate, private_now, spec};

const OPEN: &str = "app_open";
/// Longest view name asked for, in characters.
const MAX_VIEW_CHARS: usize = 32;
/// Longest calendar id or event uid asked for; the bound of an open request.
const MAX_EVENT_CHARS: usize = 1024;
const NOTE_WAIT: std::time::Duration = std::time::Duration::from_secs(8);
/// The tool name of the focus timer.
const FOCUS: &str = "focus_timer";
/// The length of a focus round when the setting `focus.minutes` is missing or
/// out of range: the Focus card's own fallback.
const FOCUS_MINUTES_DEFAULT: u32 = 25;

/// The settings pages of the frame (`PAGES` in `settings-state.svelte.ts`).
const SECTIONS: &[&str] = &[
    "general",
    "appearance",
    "colours",
    "tabs",
    "newtab",
    "search",
    "privacy",
    "focus",
    "performance",
    "profiles",
    "work",
    "ai",
    "skills",
    "memory",
    "sites",
    "mcp-server",
    "mcp",
    "mail",
    "mail-general",
    "mail-rules",
    "mail-contacts",
    "mail-encryption",
    "calendar",
    "calendar-time",
    "calendar-reminders",
    "calendar-meetings",
    "notifications",
    "permissions",
    "features",
    "accounts",
    "shortcuts",
    "about",
    "websites",
    "passwords",
    "ask",
];

/// The views `app_open` shows, each with the page it shows; `None` is the browse
/// page, which goes back to the browser.
const VIEWS: &[(&str, Option<BrowserPage>)] = &[
    ("browse", None),
    ("mail", Some(BrowserPage::Mail)),
    ("calendar", Some(BrowserPage::Calendar)),
    ("work", Some(BrowserPage::Work)),
    ("notes", Some(BrowserPage::Notes)),
    ("tasks", Some(BrowserPage::Tasks)),
    ("history", Some(BrowserPage::History)),
    ("downloads", Some(BrowserPage::Downloads)),
    ("settings", Some(BrowserPage::Settings)),
];

/// The view name and page `app_open` is asked for. A name that is not in
/// [`VIEWS`] is refused as the argument `view`.
fn parse_open(args: &Value) -> Result<(&'static str, Option<BrowserPage>), ToolRefusal> {
    if !only_keys(
        args,
        &["view", "date", "calendar_id", "uid", "note", "section"],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let asked = str_arg(args, "view", MAX_VIEW_CHARS).ok_or(ToolRefusal::Argument("view"))?;
    VIEWS
        .iter()
        .find(|(name, _)| *name == asked)
        .map(|(name, page)| (*name, *page))
        .ok_or(ToolRefusal::Argument("view"))
}

/// [`parse_open`] with the feature gate: a view of a feature switched off in
/// Settings (`BrowserPage::feature`) is refused as disabled.
fn open_of(
    args: &Value,
    stored: impl Fn(&str) -> Option<String>,
) -> Result<(&'static str, Option<BrowserPage>), ToolRefusal> {
    let (name, page) = parse_open(args)?;
    if let Some(feature) = page.and_then(BrowserPage::feature) {
        feature_gate(zephium_core::preferences::feature_enabled(stored, feature))?;
    }
    Ok((name, page))
}

/// The focus round `focus_timer` is asked for. The time feature is checked
/// first. A start takes `minutes` (5 to 180), or else the setting
/// `focus.minutes`, and the breaks of the setting `focus.breaks`, as the Focus
/// card sends them. A stop takes no length.
fn focus_of(
    args: &Value,
    stored: impl Fn(&str) -> Option<String>,
) -> Result<FocusControl, ToolRefusal> {
    feature_gate(zephium_core::preferences::feature_enabled(&stored, "time"))?;
    if !only_keys(args, &["do", "minutes"]) {
        return Err(ToolRefusal::Invalid);
    }
    let given = |key: &str| args.get(key).is_some_and(|value| !value.is_null());
    let action = str_arg(args, "do", 5).ok_or(ToolRefusal::Argument("do"))?;
    let control = match action.as_str() {
        "stop" if given("minutes") => return Err(ToolRefusal::Argument("minutes")),
        "stop" => FocusControl::Stop,
        "start" => {
            let minutes = if given("minutes") {
                let asked = uint_arg(
                    args,
                    "minutes",
                    u64::from(zephium_core::time::MIN_FOCUS_MINUTES),
                    u64::from(zephium_core::time::MAX_FOCUS_MINUTES),
                )
                .ok_or(ToolRefusal::Argument("minutes"))?;
                u32::try_from(asked).map_err(|_| ToolRefusal::Argument("minutes"))?
            } else {
                stored("focus.minutes")
                    .and_then(|value| value.parse::<u32>().ok())
                    .filter(|minutes| {
                        (u32::from(zephium_core::time::MIN_FOCUS_MINUTES)
                            ..=u32::from(zephium_core::time::MAX_FOCUS_MINUTES))
                            .contains(minutes)
                    })
                    .unwrap_or(FOCUS_MINUTES_DEFAULT)
            };
            FocusControl::Start {
                minutes,
                breaks: stored("focus.breaks").as_deref() == Some("true"),
            }
        }
        _ => return Err(ToolRefusal::Argument("do")),
    };
    // The same check the focus_control command makes.
    if control.validate() {
        Ok(control)
    } else {
        Err(ToolRefusal::Argument("minutes"))
    }
}

/// The preview rows of a focus round; the length and the breaks are the only
/// text in them.
fn focus_rows(control: &FocusControl) -> Vec<(String, String)> {
    match control {
        FocusControl::Start { minutes, breaks } => vec![
            ("Action".to_owned(), "Start".to_owned()),
            ("Minutes".to_owned(), minutes.to_string()),
            (
                "Breaks".to_owned(),
                if *breaks {
                    "Yes".to_owned()
                } else {
                    "No".to_owned()
                },
            ),
        ],
        // The only other control this tool makes is a stop.
        _ => vec![("Action".to_owned(), "Stop".to_owned())],
    }
}

/// What inside the view is to be shown.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Target {
    View,
    Day(Date),
    Event {
        calendar_id: String,
        uid: String,
        date: Date,
    },
    Note(String),
    Section(&'static str),
}

/// A `YYYY-MM-DD` date and nothing else.
fn parse_date(text: &str) -> Option<Date> {
    (text.len() == 10).then(|| text.parse().ok()).flatten()
}

/// The thing `view` is to show. An argument that belongs to another view is
/// refused by its name, and an event needs its calendar, uid and date.
fn parse_target(args: &Value, view: &str) -> Result<Target, ToolRefusal> {
    let given = |key: &str| args.get(key).is_some_and(|value| !value.is_null());
    for (key, owner) in [
        ("date", "calendar"),
        ("calendar_id", "calendar"),
        ("uid", "calendar"),
        ("note", "notes"),
        ("section", "settings"),
    ] {
        if given(key) && view != owner {
            return Err(ToolRefusal::Argument(key));
        }
    }
    let text =
        |key: &'static str, max: usize| str_arg(args, key, max).ok_or(ToolRefusal::Argument(key));
    let date = || -> Result<Date, ToolRefusal> {
        parse_date(&text("date", 10)?).ok_or(ToolRefusal::Argument("date"))
    };
    if given("calendar_id") || given("uid") {
        return Ok(Target::Event {
            calendar_id: text("calendar_id", MAX_EVENT_CHARS)?,
            uid: text("uid", MAX_EVENT_CHARS)?,
            date: date()?,
        });
    }
    if given("date") {
        return Ok(Target::Day(date()?));
    }
    if given("note") {
        let id = text("note", 64)?;
        return zephium_core::resources::valid_id(&id)
            .then_some(Target::Note(id))
            .ok_or(ToolRefusal::Argument("note"));
    }
    if given("section") {
        let asked = text("section", MAX_VIEW_CHARS)?;
        return SECTIONS
            .iter()
            .find(|section| **section == asked)
            .map(|section| Target::Section(section))
            .ok_or(ToolRefusal::Argument("section"));
    }
    Ok(Target::View)
}

/// The preview rows after the view; no name or id of the thing is shown.
fn target_rows(target: &Target) -> Vec<(String, String)> {
    let (label, value) = match target {
        Target::View => return Vec::new(),
        Target::Day(date) => ("Date", date.to_string()),
        Target::Event { date, .. } => ("Event on", date.to_string()),
        Target::Note(_) => ("Note", "1".to_owned()),
        Target::Section(section) => ("Settings page", (*section).to_owned()),
    };
    vec![(label.to_owned(), value)]
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let names: Vec<&str> = VIEWS.iter().map(|(name, _)| *name).collect();
    vec![spec(
        OPEN,
        "Open a view of the app: browse, mail, calendar, work, notes, tasks, history, downloads or settings. It can also show a day or one event of the calendar, one note or one settings page. One mail cannot be opened. A view of a feature switched off in Settings cannot be opened.",
        json!({
            "view": {
                "type": "string",
                "enum": names,
                "description": "The view to open; browse goes back to the browser."
            },
            "date": {
                "type": "string",
                "maxLength": 10,
                "description": "With view calendar: the day to show, YYYY-MM-DD."
            },
            "calendar_id": {
                "type": "string",
                "maxLength": MAX_EVENT_CHARS,
                "description": "With view calendar, uid and date: the calendar of the event to show."
            },
            "uid": {
                "type": "string",
                "maxLength": MAX_EVENT_CHARS,
                "description": "With view calendar, calendar_id and date: the uid of the event to show."
            },
            "note": {
                "type": "string",
                "maxLength": 64,
                "description": "With view notes: the id of the note to show."
            },
            "section": {
                "type": "string",
                "enum": SECTIONS,
                "description": "With view settings: the settings page to show."
            }
        }),
        &["view"],
        Source::Browser,
        Risk::Change,
    ),
    spec(
        FOCUS,
        "Start or stop the focus round of the app's Focus timer. A start takes a length from 5 to 180 minutes; without one, the length in Settings counts. Stop ends the running round.",
        json!({
            "do": {
                "type": "string",
                "enum": ["start", "stop"],
                "description": "Start a focus round, or stop the running one."
            },
            "minutes": {
                "type": "integer",
                "minimum": zephium_core::time::MIN_FOCUS_MINUTES,
                "maximum": zephium_core::time::MAX_FOCUS_MINUTES,
                "description": "With start: the length of the round in minutes."
            }
        }),
        &["do"],
        Source::Browser,
        Risk::Change,
    ),
    ]
}

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "app_control",
        action: "open",
        inner: OPEN,
        outside: false,
    },
    Row {
        group: "app_control",
        action: "focus",
        inner: FOCUS,
        outside: false,
    },
];

pub(crate) struct AppViewsTools {
    app: tauri::AppHandle,
}

impl AppViewsTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl AppViewsTools {
    async fn note_exists(&self, profile: ProfileId, id: &str) -> Result<(), ToolRefusal> {
        let shell = self
            .app
            .try_state::<zephium_app::Handle>()
            .ok_or(ToolRefusal::Unavailable)?;
        let receiver = shell.note_call(profile, NoteCall::Get { id: id.to_owned() });
        let reply = tokio::task::spawn_blocking(move || receiver.recv_timeout(NOTE_WAIT))
            .await
            .map_err(|_| ToolRefusal::Unavailable)?
            .map_err(|_| ToolRefusal::Unavailable)?;
        // A reply for another profile is never taken for this one.
        match (reply.profile, reply.response) {
            (Some(owner), NoteResponse::Record { .. }) if owner == profile.to_string() => Ok(()),
            (
                _,
                NoteResponse::Error {
                    error: NoteError::NotFound,
                },
            ) => Err(ToolRefusal::NotFound),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// The open request of the event: its occurrence on `date`.
    async fn event_request(
        &self,
        calendar_id: String,
        uid: String,
        date: Date,
    ) -> Result<crate::calendar::CalendarOpenRequestV1, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        let zone = zephium_calendar::tz::viewer_zone();
        let start = |date: Date| {
            date.to_zoned(zone.clone())
                .map(|zoned| zoned.timestamp())
                .map_err(|_| ToolRefusal::Argument("date"))
        };
        let next = date
            .checked_add(Span::new().days(1))
            .map_err(|_| ToolRefusal::Argument("date"))?;
        let (from, to) = (start(date)?, start(next)?);
        let events = tokio::task::spawn_blocking(move || service.events(from, to))
            .await
            .map_err(|_| ToolRefusal::Unavailable)?
            .map_err(|_| ToolRefusal::Unavailable)?;
        crate::calendar::event_open_request(&events.occurrences, &calendar_id, &uid)
            .ok_or(ToolRefusal::NotFound)
    }

    /// Sends one command to the shell; an admitted command counts as sent.
    fn send(&self, command: Command) -> Result<(), ToolRefusal> {
        let shell = self
            .app
            .try_state::<zephium_app::Handle>()
            .ok_or(ToolRefusal::Unavailable)?;
        crate::dispatch_operation(&self.app, &shell, command)
            .accepted
            .then_some(())
            .ok_or(ToolRefusal::Unavailable)
    }

    fn show_page(&self, page: Option<BrowserPage>) -> Result<(), ToolRefusal> {
        self.send(Command::ShowBrowserPage(page))
    }
}

impl AppTools for AppViewsTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            if request.name == FOCUS {
                let control = focus_of(&request.args, crate::app_setting)?;
                return Ok(ToolPreview {
                    label: "Focus timer".to_owned(),
                    rows: focus_rows(&control),
                    body: None,
                    items: 1,
                });
            }
            if request.name != OPEN {
                return Err(ToolRefusal::Invalid);
            }
            let (view, _) = open_of(&request.args, crate::app_setting)?;
            let mut rows = vec![("View".to_owned(), view.to_owned())];
            rows.extend(target_rows(&parse_target(&request.args, view)?));
            Ok(ToolPreview {
                label: "Open a view".to_owned(),
                rows,
                body: None,
                items: 0,
            })
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            if request.name == FOCUS {
                let control = focus_of(&request.args, crate::app_setting)?;
                let content = match &control {
                    FocusControl::Start { minutes, .. } => {
                        format!("Asked the focus timer to start a round of {minutes} minutes.")
                    }
                    _ => "Asked the focus timer to stop.".to_owned(),
                };
                // The focus_control command refuses a new round while the app closes.
                if crate::shutdown_started(&self.app) {
                    return Err(ToolRefusal::Unavailable);
                }
                self.send(Command::Focus(control))?;
                return Ok(ToolOutput {
                    content,
                    undo: None,
                });
            }
            if request.name != OPEN {
                return Err(ToolRefusal::Invalid);
            }
            let (view, page) = open_of(&request.args, crate::app_setting)?;
            let content = match parse_target(&request.args, view)? {
                Target::View => {
                    self.show_page(page)?;
                    format!("Showed the {view} view.")
                }
                Target::Day(date) => {
                    let day = crate::calendar::day_open_request(&date.to_string());
                    crate::calendar::open_from_toast(&self.app, Some(day));
                    format!("Showed {date} in the calendar.")
                }
                Target::Event {
                    calendar_id,
                    uid,
                    date,
                } => {
                    let event = self.event_request(calendar_id, uid, date).await?;
                    crate::calendar::open_from_toast(&self.app, Some(event));
                    "Showed the event in the calendar.".to_owned()
                }
                // The launcher's request: the note opens where notes already are.
                Target::Note(id) => {
                    self.note_exists(request.profile, &id).await?;
                    let opened = crate::try_emit_to_privileged(
                        &self.app,
                        crate::MAIN_LABEL,
                        "zephium:note-open-requested",
                        &crate::NoteOpenRequested {
                            profile: request.profile.to_string(),
                            id,
                        },
                    );
                    if !opened {
                        return Err(ToolRefusal::Unavailable);
                    }
                    "Showed the note.".to_owned()
                }
                Target::Section(section) => {
                    let shown = crate::try_emit_to_privileged(
                        &self.app,
                        crate::MAIN_LABEL,
                        crate::EVENT_UI,
                        &format!("settings.section.{section}"),
                    );
                    if !shown {
                        return Err(ToolRefusal::Unavailable);
                    }
                    self.show_page(page)?;
                    format!("Showed the {section} settings page.")
                }
            };
            Ok(ToolOutput {
                content,
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(view: &str) -> Value {
        json!({ "view": view })
    }

    fn nothing_stored(_: &str) -> Option<String> {
        None
    }

    /// Every setting of a feature is off except the one named.
    fn only_off(setting: &'static str) -> impl Fn(&str) -> Option<String> {
        move |key: &str| (key == setting).then(|| "false".to_owned())
    }

    #[test]
    fn every_view_shows_its_own_page() {
        for (view, page) in [
            ("browse", None),
            ("mail", Some(BrowserPage::Mail)),
            ("calendar", Some(BrowserPage::Calendar)),
            ("work", Some(BrowserPage::Work)),
            ("notes", Some(BrowserPage::Notes)),
            ("tasks", Some(BrowserPage::Tasks)),
            ("history", Some(BrowserPage::History)),
            ("downloads", Some(BrowserPage::Downloads)),
            ("settings", Some(BrowserPage::Settings)),
        ] {
            assert_eq!(
                open_of(&open(view), nothing_stored),
                Ok((view, page)),
                "{view}"
            );
        }
        assert_eq!(VIEWS.len(), 9);
    }

    #[test]
    fn a_view_of_a_switched_off_feature_is_refused_as_disabled() {
        for (view, setting) in [
            ("mail", "mail.enabled"),
            ("calendar", "calendar.enabled"),
            ("work", "work.enabled"),
            ("notes", "notes.enabled"),
            ("tasks", "tasks.enabled"),
        ] {
            assert_eq!(
                open_of(&open(view), only_off(setting)),
                Err(ToolRefusal::Disabled),
                "{view}"
            );
        }
    }

    #[test]
    fn views_without_a_feature_open_even_when_every_feature_is_off() {
        let all_off = |key: &str| key.ends_with(".enabled").then(|| "false".to_owned());
        for view in ["browse", "history", "downloads", "settings"] {
            assert!(open_of(&open(view), all_off).is_ok(), "{view}");
        }
        assert_eq!(open_of(&open("mail"), all_off), Err(ToolRefusal::Disabled));
    }

    #[test]
    fn arguments_are_closed_and_a_view_must_be_one_of_the_list() {
        assert_eq!(parse_open(&json!({})), Err(ToolRefusal::Argument("view")));
        assert_eq!(parse_open(&open("")), Err(ToolRefusal::Argument("view")));
        assert_eq!(
            parse_open(&json!({"view": 5})),
            Err(ToolRefusal::Argument("view"))
        );
        assert_eq!(
            parse_open(&json!({"view": null})),
            Err(ToolRefusal::Argument("view"))
        );
        assert_eq!(
            parse_open(&open(&"x".repeat(40))),
            Err(ToolRefusal::Argument("view"))
        );
        for view in ["bookmarks", "Mail", "inbox", "ask", "pdf"] {
            assert_eq!(
                parse_open(&open(view)),
                Err(ToolRefusal::Argument("view")),
                "{view}"
            );
        }
        assert_eq!(
            parse_open(&json!({"view": "mail", "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(parse_open(&Value::Null), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn a_padded_view_name_is_trimmed() {
        assert_eq!(
            parse_open(&open("  calendar ")),
            Ok(("calendar", Some(BrowserPage::Calendar)))
        );
    }

    /// The spec of the tool named `name`.
    fn spec_of(name: &str) -> ToolSpec {
        tool_specs()
            .into_iter()
            .find(|spec| spec.def.name == name)
            .expect("spec")
    }

    #[test]
    fn app_open_is_a_closed_change_in_the_browser_source() {
        let spec = spec_of(OPEN);
        assert_eq!(spec.def.name, OPEN);
        assert_eq!(spec.risk, Risk::Change);
        assert_eq!(spec.source, Source::Browser);
        assert_eq!(spec.def.schema["additionalProperties"], json!(false));
        assert_eq!(spec.def.schema["required"], json!(["view"]));
        assert_eq!(
            spec.def.schema["properties"]["view"]["enum"]
                .as_array()
                .map(Vec::len),
            Some(VIEWS.len())
        );
    }

    #[test]
    fn focus_timer_is_a_closed_change_in_the_browser_source() {
        let spec = spec_of(FOCUS);
        assert_eq!(spec.def.name, FOCUS);
        assert_eq!(spec.risk, Risk::Change);
        assert_eq!(spec.source, Source::Browser);
        assert_eq!(spec.def.schema["additionalProperties"], json!(false));
        assert_eq!(spec.def.schema["required"], json!(["do"]));
        assert_eq!(
            spec.def.schema["properties"]["do"]["enum"],
            json!(["start", "stop"])
        );
        assert_eq!(
            spec.def.schema["properties"]["minutes"]["minimum"],
            json!(5)
        );
        assert_eq!(
            spec.def.schema["properties"]["minutes"]["maximum"],
            json!(180)
        );
    }

    #[test]
    fn the_rows_put_both_tools_in_app_control_for_ask_only() {
        assert_eq!(tool_specs().len(), 2);
        assert_eq!(ROWS.len(), 2);
        assert_eq!(ROWS[0].group, "app_control");
        assert_eq!(ROWS[0].action, "open");
        assert_eq!(ROWS[0].inner, OPEN);
        assert!(!ROWS[0].outside);
        assert_eq!(ROWS[1].group, "app_control");
        assert_eq!(ROWS[1].action, "focus");
        assert_eq!(ROWS[1].inner, FOCUS);
        assert!(!ROWS[1].outside);
    }

    /// The stored settings a focus round reads: its length and its breaks.
    fn focus_settings(
        minutes: &'static str,
        breaks: &'static str,
    ) -> impl Fn(&str) -> Option<String> {
        move |key: &str| match key {
            "focus.minutes" => Some(minutes.to_owned()),
            "focus.breaks" => Some(breaks.to_owned()),
            _ => None,
        }
    }

    fn start(minutes: u32, breaks: bool) -> FocusControl {
        FocusControl::Start { minutes, breaks }
    }

    #[test]
    fn a_start_takes_the_length_asked_or_the_setting() {
        assert_eq!(
            focus_of(&json!({"do": "start"}), nothing_stored),
            Ok(start(25, false))
        );
        assert_eq!(
            focus_of(&json!({"do": "start"}), focus_settings("45", "true")),
            Ok(start(45, true))
        );
        assert_eq!(
            focus_of(
                &json!({"do": "start", "minutes": 90}),
                focus_settings("45", "true")
            ),
            Ok(start(90, true))
        );
        assert_eq!(
            focus_of(&json!({"do": "start", "minutes": 5}), nothing_stored),
            Ok(start(5, false))
        );
        assert_eq!(
            focus_of(&json!({"do": "start", "minutes": 180}), nothing_stored),
            Ok(start(180, false))
        );
        assert_eq!(
            focus_of(
                &json!({"do": "start", "minutes": null}),
                focus_settings("45", "false")
            ),
            Ok(start(45, false))
        );
    }

    #[test]
    fn a_setting_out_of_range_or_not_a_number_falls_back_to_the_default_length() {
        for minutes in ["400", "4", "x", ""] {
            assert_eq!(
                focus_of(&json!({"do": "start"}), focus_settings(minutes, "false")),
                Ok(start(25, false)),
                "{minutes}"
            );
        }
    }

    #[test]
    fn a_length_outside_five_to_180_or_not_a_whole_number_is_refused_by_name() {
        for args in [
            json!({"do": "start", "minutes": 4}),
            json!({"do": "start", "minutes": 181}),
            json!({"do": "start", "minutes": 0}),
            json!({"do": "start", "minutes": -5}),
            json!({"do": "start", "minutes": 25.5}),
            json!({"do": "start", "minutes": "25"}),
            json!({"do": "start", "minutes": true}),
        ] {
            assert_eq!(
                focus_of(&args, nothing_stored),
                Err(ToolRefusal::Argument("minutes")),
                "{args}"
            );
        }
    }

    #[test]
    fn a_stop_takes_no_length_and_do_must_be_start_or_stop() {
        assert_eq!(
            focus_of(&json!({"do": "stop"}), nothing_stored),
            Ok(FocusControl::Stop)
        );
        assert_eq!(
            focus_of(&json!({"do": "stop", "minutes": 25}), nothing_stored),
            Err(ToolRefusal::Argument("minutes"))
        );
        assert_eq!(
            focus_of(&json!({}), nothing_stored),
            Err(ToolRefusal::Argument("do"))
        );
        for action in ["skip", "allow", "Start", "pause", ""] {
            assert_eq!(
                focus_of(&json!({ "do": action }), nothing_stored),
                Err(ToolRefusal::Argument("do")),
                "{action}"
            );
        }
        for args in [
            json!({"do": 5}),
            json!({"do": null}),
            json!({"do": "x".repeat(20)}),
        ] {
            assert_eq!(
                focus_of(&args, nothing_stored),
                Err(ToolRefusal::Argument("do")),
                "{args}"
            );
        }
        assert_eq!(
            focus_of(&json!({"do": "start", "breaks": true}), nothing_stored),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_start_or_a_stop_is_refused_as_disabled_when_the_time_feature_is_off() {
        for args in [json!({"do": "start"}), json!({"do": "stop"})] {
            assert_eq!(
                focus_of(&args, only_off("time.enabled")),
                Err(ToolRefusal::Disabled),
                "{args}"
            );
        }
    }

    #[test]
    fn the_preview_names_the_action_and_the_length() {
        assert_eq!(
            focus_rows(&start(25, false)),
            vec![
                ("Action".to_owned(), "Start".to_owned()),
                ("Minutes".to_owned(), "25".to_owned()),
                ("Breaks".to_owned(), "No".to_owned()),
            ]
        );
        assert_eq!(
            focus_rows(&FocusControl::Stop),
            vec![("Action".to_owned(), "Stop".to_owned())]
        );
    }

    #[test]
    fn no_setting_about_security_permissions_or_the_ai_is_in_ask_may_use() {
        const FORBIDDEN: &[&str] = &[
            "ai.",
            "ask.",
            "assist",
            "mcp",
            "permission",
            "password",
            "account",
            "key",
            "token",
            "secret",
            "sign",
            "site",
            "extension",
            "blocker",
            "privacy",
            "security",
            "private",
            "clear",
            "history",
        ];
        for key in super::super::settings::ASK_MAY_USE {
            for &word in FORBIDDEN {
                assert!(!key.contains(word), "{key} has {word}");
            }
        }
    }

    #[test]
    fn each_view_takes_its_own_target() {
        let of = |args: Value| parse_target(&args, args["view"].as_str().unwrap_or_default());
        let day: Date = "2026-12-31".parse().expect("date");
        assert_eq!(of(open("calendar")), Ok(Target::View));
        assert_eq!(
            of(json!({"view": "calendar", "date": "2026-12-31"})),
            Ok(Target::Day(day))
        );
        assert_eq!(
            of(json!({"view": "calendar", "date": "2026-12-31", "calendar_id": "c", "uid": "u"})),
            Ok(Target::Event {
                calendar_id: "c".to_owned(),
                uid: "u".to_owned(),
                date: day,
            })
        );
        assert_eq!(
            of(json!({"view": "settings", "section": "appearance"})),
            Ok(Target::Section("appearance"))
        );
    }

    #[test]
    fn a_target_that_is_missing_wrong_too_long_or_of_another_view_is_named() {
        let of = |args: Value| parse_target(&args, args["view"].as_str().unwrap_or_default());
        let long = "x".repeat(MAX_EVENT_CHARS + 1);
        for (args, key) in [
            (json!({"view": "mail", "date": "2026-12-31"}), "date"),
            (json!({"view": "calendar", "note": "a"}), "note"),
            (json!({"view": "notes", "section": "about"}), "section"),
            (json!({"view": "calendar", "date": "31.12.2026"}), "date"),
            (json!({"view": "calendar", "date": "2026-02-30"}), "date"),
            (json!({"view": "calendar", "date": 5}), "date"),
            (
                json!({"view": "calendar", "uid": "u", "date": "2026-12-31"}),
                "calendar_id",
            ),
            (
                json!({"view": "calendar", "calendar_id": "c", "date": "2026-12-31"}),
                "uid",
            ),
            (
                json!({"view": "calendar", "calendar_id": "c", "uid": "u"}),
                "date",
            ),
            (
                json!({"view": "calendar", "calendar_id": "c", "uid": long}),
                "uid",
            ),
            (json!({"view": "notes", "note": "not an id!"}), "note"),
            (json!({"view": "notes", "note": long}), "note"),
            (json!({"view": "settings", "section": "nowhere"}), "section"),
        ] {
            assert_eq!(of(args.clone()), Err(ToolRefusal::Argument(key)), "{args}");
        }
    }
}
