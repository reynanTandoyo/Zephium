//! Calendar search and event details for Ask Zephium and outside AI apps (T-1364):
//! `calendar_search` (the events of the visible calendars whose title, notes, place or
//! guests contain some words, one line each as `calendar_list`) and `calendar_event`
//! (every detail of one event of one visible calendar: times, time zone, place, notes,
//! repeat rule in words, reminders, organizer, guests with their answers, and whether
//! it has an online link). Both are `ReadPrivate`. `calendar_copy` and
//! `calendar_move` (T-1368) are changes, in the order of the interface: the new
//! event is stored first, and a move deletes the original only after that. Events
//! with guests, or organized by someone else, are refused. The text of an event is untrusted;
//! the service frames a result before the model sees it. Both refuse while a private
//! window is in front and while Calendar is off, in the preview and in the run.

use serde_json::{json, Value};
use zephium_calendar::api::{
    CalendarEventDraftV1, CalendarOccurrenceV1, CalendarRecurrenceV1, CalendarSyncReportV1,
    CalendarV1,
};
use zephium_calendar::jiff::civil::DateTime;
use zephium_calendar::jiff::tz::TimeZone;
use zephium_calendar::jiff::Timestamp;
use zephium_calendar::model::{Alarm, Event, EventTime, PartStat, Person, TimeKind};
use zephium_calendar::recurrence;
use zephium_calendar::CalendarError;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    bool_arg, only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::calendar_read::event_line;
use super::calendar_series::{has_guests, merge_parts, repeats, shifted_rule};
use super::calendar_write::{
    before_text, draft_of_event, moved_text, parse_day, parse_local, undo_after, write_failed,
    CalendarWriteTools, MAX_UID,
};
use super::common::{feature_gate, join_bounded, join_bounded_within, one_line, private_now, spec};

const SEARCH: &str = "calendar_search";
const DETAILS: &str = "calendar_event";
const SHOW: &str = "calendar_show";
const SYNC: &str = "calendar_sync";
const COPY: &str = "calendar_copy";
const MOVE: &str = "calendar_move";
/// The longest search text, in characters (the service takes at most this many).
const MAX_QUERY: usize = 200;
const CALENDAR_CHARS: usize = 64;
const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: u64 = 30;
const TITLE_CHARS: usize = 200;
const PLACE_CHARS: usize = 200;
const NAME_CHARS: usize = 100;
const EMAIL_CHARS: usize = 254;
/// Most guests listed; the rest are counted in one line.
const MAX_GUESTS: usize = 30;
/// Most reminders listed; the rest are counted.
const MAX_REMINDERS: usize = 10;
/// The longest description, in characters.
const NOTES_CHARS: usize = 4_000;
/// Bytes the detail lines may take; the notes follow them within the result bound.
const HEADER_BYTES: usize = 8_000;

// The detail lines and the notes together stay within one tool result.
const _: () = assert!(HEADER_BYTES + NOTES_CHARS * 4 + 16 <= MAX_RESULT_BYTES);

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "calendar_manage",
        action: "copy",
        inner: "calendar_copy",
        outside: true,
    },
    Row {
        group: "calendar_manage",
        action: "move",
        inner: "calendar_move",
        outside: true,
    },
    Row {
        group: "calendar_find",
        action: "search",
        inner: "calendar_search",
        outside: true,
    },
    Row {
        group: "calendar_find",
        action: "details",
        inner: "calendar_event",
        outside: true,
    },
    Row {
        group: "calendar_manage",
        action: "show",
        inner: "calendar_show",
        outside: true,
    },
    Row {
        group: "calendar_manage",
        action: "sync",
        inner: "calendar_sync",
        outside: true,
    },
];

pub(crate) struct CalendarMoreTools {
    app: tauri::AppHandle,
}

impl CalendarMoreTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }

    fn gate(&self) -> Result<(), ToolRefusal> {
        private_now()?;
        feature_gate(crate::calendar::ask_enabled())
    }
}

// -- pure parts --------------------------------------------------------------

/// The words and the limit of `calendar_search`.
fn parse_search(args: &Value) -> Result<(String, usize), ToolRefusal> {
    if !only_keys(args, &["query", "limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    let query = str_arg(args, "query", MAX_QUERY)
        .filter(|query| !query.chars().any(char::is_control))
        .ok_or(ToolRefusal::Argument("query"))?;
    let limit = match args.get("limit") {
        None | Some(Value::Null) => DEFAULT_LIMIT,
        Some(_) => uint_arg(args, "limit", 1, MAX_LIMIT)
            .and_then(|limit| usize::try_from(limit).ok())
            .ok_or(ToolRefusal::Argument("limit"))?,
    };
    Ok((query, limit))
}

/// The calendar id and the uid of `calendar_event`.
fn parse_details(args: &Value) -> Result<(String, String), ToolRefusal> {
    if !only_keys(args, &["calendar", "uid"]) {
        return Err(ToolRefusal::Invalid);
    }
    let calendar = str_arg(args, "calendar", CALENDAR_CHARS)
        .filter(|id| !id.chars().any(char::is_control))
        .ok_or(ToolRefusal::Argument("calendar"))?;
    let uid = str_arg(args, "uid", MAX_UID)
        .filter(|uid| !uid.chars().any(char::is_control))
        .ok_or(ToolRefusal::Argument("uid"))?;
    Ok((calendar, uid))
}

/// The calendar id and the visibility of `calendar_show`.
fn parse_show(args: &Value) -> Result<(String, bool), ToolRefusal> {
    if !only_keys(args, &["calendar", "visible"]) {
        return Err(ToolRefusal::Invalid);
    }
    let calendar = str_arg(args, "calendar", CALENDAR_CHARS)
        .filter(|id| !id.chars().any(char::is_control))
        .ok_or(ToolRefusal::Argument("calendar"))?;
    let visible = bool_arg(args, "visible").ok_or(ToolRefusal::Argument("visible"))?;
    Ok((calendar, visible))
}

/// `calendar_sync` takes no argument.
fn parse_sync(args: &Value) -> Result<(), ToolRefusal> {
    if args.is_null() || only_keys(args, &[]) {
        Ok(())
    } else {
        Err(ToolRefusal::Invalid)
    }
}

/// What `calendar_copy` or `calendar_move` asks for.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Transfer {
    calendar: String,
    uid: String,
    to: Option<String>,
    start: Option<String>,
}

fn parse_transfer(tool: &str, args: &Value) -> Result<Transfer, ToolRefusal> {
    let keys: &[&str] = if tool == MOVE {
        &["calendar", "uid", "to_calendar"]
    } else {
        &["calendar", "uid", "to_calendar", "start"]
    };
    if !only_keys(args, keys) {
        return Err(ToolRefusal::Invalid);
    }
    let text = |key: &'static str, max: usize| {
        str_arg(args, key, max)
            .filter(|text| !text.chars().any(char::is_control))
            .ok_or(ToolRefusal::Argument(key))
    };
    let given = |key: &str| !matches!(args.get(key), None | Some(Value::Null));
    let to = if tool == MOVE || given("to_calendar") {
        Some(text("to_calendar", CALENDAR_CHARS)?)
    } else {
        None
    };
    let start = if given("start") {
        Some(text("start", 16)?)
    } else {
        None
    };
    Ok(Transfer {
        calendar: text("calendar", CALENDAR_CHARS)?,
        uid: text("uid", MAX_UID)?,
        to,
        start,
    })
}

/// The calendar the new event goes into. A move needs a writable source and
/// another writable calendar. A copy without a target stays in its calendar, or,
/// when that takes no new events, goes into the usual one, as Duplicate does.
fn target_calendar(
    tool: &str,
    calendars: &[CalendarV1],
    asked: &Transfer,
) -> Result<(CalendarV1, CalendarV1), ToolRefusal> {
    let find = |id: &str| {
        calendars
            .iter()
            .find(|calendar| calendar.id == id)
            .ok_or(ToolRefusal::NotFound)
    };
    let source = find(&asked.calendar)?;
    if tool == MOVE && source.read_only {
        return Err(ToolRefusal::Argument("calendar"));
    }
    let target = match asked.to.as_deref() {
        Some(id) => find(id)?,
        None if !source.read_only => source,
        None => calendars
            .iter()
            .find(|calendar| !calendar.read_only && calendar.visible)
            .ok_or(ToolRefusal::NotFound)?,
    };
    if target.read_only || (tool == MOVE && target.id == source.id) {
        return Err(ToolRefusal::Argument("to_calendar"));
    }
    Ok((source.clone(), target.clone()))
}

/// The person's own event: no organizer, `own` (the address of the account) as
/// organizer, or a Google calendar itself, which Google names for the events of
/// a shared or secondary calendar.
fn own_organizer(event: &Event, own: &str) -> bool {
    event.organizer.as_ref().is_none_or(|organizer| {
        let email = organizer.email.to_ascii_lowercase();
        (!own.is_empty() && email.eq_ignore_ascii_case(own))
            || email.ends_with("@group.calendar.google.com")
    })
}

const MEETING: ToolRefusal = ToolRefusal::Because(
    "This is a meeting with guests or of another organizer, so it cannot be copied or moved. Nothing was changed.",
);
const SERIES_MOVE: ToolRefusal = ToolRefusal::Because(
    "A repeating event cannot be moved to another calendar, only copied. Nothing was changed.",
);
const SERIES_COPY: ToolRefusal = ToolRefusal::Because(
    "The dates of this repeating event follow no single rule, so it cannot be copied. Nothing was changed.",
);

/// The draft of the new event made from the stored `parts` of a uid. An event
/// with guests or another person as organizer belongs to its calendar. A series
/// is not moved; its copy keeps the rule but not the changes to single dates.
fn transfer_draft(
    tool: &str,
    parts: Vec<Event>,
    start: Option<&str>,
    viewer: &TimeZone,
    own: &str,
) -> Result<(CalendarEventDraftV1, bool), ToolRefusal> {
    let mut parts = merge_parts(parts);
    if parts.is_empty() {
        return Err(ToolRefusal::NotFound);
    }
    let foreign = parts
        .iter()
        .flat_map(|part| std::iter::once(part).chain(part.overrides.iter()))
        .any(|event| !own_organizer(event, own));
    if has_guests(&parts) || foreign {
        return Err(MEETING);
    }
    let series = repeats(&parts);
    if series && tool == MOVE {
        return Err(SERIES_MOVE);
    }
    let event = parts.pop().ok_or(ToolRefusal::NotFound)?;
    if series && (event.rrule.is_none() || !event.rdates.is_empty()) {
        return Err(SERIES_COPY);
    }
    let mut draft = draft_of_event(&event)?;
    draft.rrule.clone_from(&event.rrule);
    let Some(start) = start else {
        return Ok((draft, series));
    };
    let bad = ToolRefusal::Argument("start");
    let length = event.end.local - event.start.local;
    let new: DateTime = if event.start.is_date() {
        parse_day(start).ok_or(bad)?.at(0, 0, 0, 0)
    } else {
        parse_local(start).ok_or(bad)?
    };
    let end = new.checked_add(length).map_err(|_| bad)?;
    if event.start.is_date() {
        draft.start = new.date().to_string();
        draft.end = end.date().to_string();
    } else {
        draft.start = moved_text(new, &event.start, viewer).ok_or(bad)?;
        draft.end = moved_text(end, &event.end, viewer).ok_or(bad)?;
    }
    if let Some(rule) = &event.rrule {
        draft.rrule = Some(shifted_rule(rule, event.start.local.date(), new.date()).ok_or(bad)?);
    }
    Ok((draft, series))
}

/// Accounts that worked and accounts that failed in one sync, counted once each.
/// An account worked when every one of its calendars refreshed; one calendar that
/// did not makes the account failed. A calendar the report names but the list
/// does not know is left out.
fn sync_counts(calendars: &[CalendarV1], report: &CalendarSyncReportV1) -> (usize, usize) {
    let mut accounts: Vec<(&str, bool)> = Vec::new();
    for outcome in &report.outcomes {
        let Some(calendar) = calendars
            .iter()
            .find(|calendar| calendar.id == outcome.calendar_id)
        else {
            continue;
        };
        let ok = outcome.error.is_none();
        match accounts
            .iter()
            .position(|(account, _)| *account == calendar.account_id)
        {
            Some(index) => accounts[index].1 &= ok,
            None => accounts.push((calendar.account_id.as_str(), ok)),
        }
    }
    let worked = accounts.iter().filter(|(_, ok)| *ok).count();
    (worked, accounts.len() - worked)
}

/// Validates a call and describes it. The gates are applied by the caller. The
/// card shows no event text.
fn check(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
    match tool {
        COPY | MOVE => {
            parse_transfer(tool, args)?;
            let label = if tool == MOVE {
                "Move an event to another calendar"
            } else {
                "Copy a calendar event"
            };
            Ok(ToolPreview {
                label: label.to_owned(),
                rows: Vec::new(),
                body: None,
                items: 1,
            })
        }
        SHOW => {
            let (_, visible) = parse_show(args)?;
            let label = if visible {
                "Show a calendar"
            } else {
                "Hide a calendar"
            };
            Ok(ToolPreview {
                label: label.to_owned(),
                rows: Vec::new(),
                body: None,
                items: 1,
            })
        }
        SYNC => {
            parse_sync(args)?;
            Ok(ToolPreview {
                label: "Sync all calendars".to_owned(),
                rows: Vec::new(),
                body: None,
                items: 1,
            })
        }
        SEARCH => {
            let (_, limit) = parse_search(args)?;
            Ok(ToolPreview {
                label: "Search calendar events".to_owned(),
                rows: vec![("Most results".to_owned(), limit.to_string())],
                body: None,
                items: 0,
            })
        }
        DETAILS => {
            parse_details(args)?;
            Ok(ToolPreview {
                label: "Show an event's details".to_owned(),
                rows: Vec::new(),
                body: None,
                items: 0,
            })
        }
        _ => Err(ToolRefusal::Invalid),
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let uid = json!({
        "type": "string",
        "maxLength": MAX_UID,
        "description": "From calendar_find."
    });
    let calendar = json!({
        "type": "string",
        "maxLength": CALENDAR_CHARS,
        "description": "From calendar_find."
    });
    vec![
        spec(
            COPY,
            "Copy an event without guests. Without to_calendar it is a duplicate. start moves the copy.",
            json!({
                "calendar": calendar.clone(),
                "uid": uid.clone(),
                "to_calendar": {"type": "string", "maxLength": CALENDAR_CHARS},
                "start": {"type": "string", "maxLength": 16, "description": "YYYY-MM-DDTHH:MM, or YYYY-MM-DD for all day."}
            }),
            &["calendar", "uid"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            MOVE,
            "Move a single event without guests to another calendar.",
            json!({
                "calendar": calendar,
                "uid": uid.clone(),
                "to_calendar": {"type": "string", "maxLength": CALENDAR_CHARS}
            }),
            &["calendar", "uid", "to_calendar"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            SEARCH,
            "Find events in the visible calendars whose title, notes, place or guests contain the words. Up to 30, one per line as in calendar_list.",
            json!({
                "query": {"type": "string", "maxLength": MAX_QUERY},
                "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT}
            }),
            &["query"],
            Source::Calendar,
            Risk::ReadPrivate,
        ),
        spec(
            DETAILS,
            "Show all details of one calendar event: times, time zone, place, notes, repeat rule, reminders, organizer, guests with their answers and whether it has an online link.",
            json!({
                "calendar": {
                    "type": "string",
                    "maxLength": CALENDAR_CHARS,
                    "description": "A calendar id from calendar_list."
                },
                "uid": uid
            }),
            &["calendar", "uid"],
            Source::Calendar,
            Risk::ReadPrivate,
        ),
        spec(
            SHOW,
            "Show or hide one calendar. Hidden calendars are left out of event lists, searches and reminders.",
            json!({
                "calendar": {
                    "type": "string",
                    "maxLength": CALENDAR_CHARS,
                    "description": "A calendar id from calendar_list."
                },
                "visible": {
                    "type": "boolean",
                    "description": "true to show the calendar, false to hide it."
                }
            }),
            &["calendar", "visible"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            SYNC,
            "Refresh all calendars from their servers now. Answers how many accounts worked and how many failed.",
            json!({}),
            &[],
            Source::Calendar,
            Risk::Change,
        ),
    ]
}

/// The detail lines of one stored event, then its notes. Times are as stored: a
/// series shows its master's first occurrence.
fn details_text(event: &Event, calendar_name: &str) -> String {
    let mut lines = vec![
        format!("Title: {}", or_none(one_line(&event.summary, TITLE_CHARS))),
        format!("Calendar: {}", or_none(one_line(calendar_name, NAME_CHARS))),
        format!("Status: {}", event.status.as_str()),
        format!("Start: {}", at_text(&event.start)),
        format!("End: {}", end_text(&event.start, &event.end)),
        format!("Time zone: {}", zone_text(&event.start)),
        format!("Place: {}", or_none(one_line(&event.location, PLACE_CHARS))),
        format!(
            "Online link: {}",
            yes_no(
                event
                    .url
                    .as_deref()
                    .is_some_and(|url| !url.trim().is_empty())
            )
        ),
        format!("Repeats: {}", repeat_text(event)),
        format!("Reminders: {}", reminders_text(&event.alarms)),
    ];
    if let Some(organizer) = &event.organizer {
        lines.push(format!("Organizer: {}", person_text(organizer)));
    }
    lines.extend(guest_lines(&event.attendees));
    let header = join_bounded_within(&lines, HEADER_BYTES);
    let notes = notes_text(&event.description);
    let notes = if notes.trim().is_empty() {
        "none".to_owned()
    } else {
        notes
    };
    format!("{header}\nNotes:\n{notes}")
}

fn or_none(text: String) -> String {
    if text.is_empty() {
        "none".to_owned()
    } else {
        text
    }
}

fn yes_no(flag: bool) -> &'static str {
    if flag {
        "yes"
    } else {
        "no"
    }
}

/// A start or end as stored: `YYYY-MM-DD` for a whole day, else `YYYY-MM-DD HH:MM`
/// in the time's own zone (UTC for an instant).
fn at_text(time: &EventTime) -> String {
    if time.is_date() {
        time.local.date().to_string()
    } else {
        time.local.strftime("%Y-%m-%d %H:%M").to_string()
    }
}

/// The end of an event. The end of a whole-day event is the day after its last day.
fn end_text(start: &EventTime, end: &EventTime) -> String {
    if start.is_date() {
        format!("{} (the day after the last day)", at_text(end))
    } else {
        at_text(end)
    }
}

fn zone_text(start: &EventTime) -> String {
    match &start.kind {
        TimeKind::Zoned(zone) => zone.iana_name().unwrap_or("UTC").to_owned(),
        TimeKind::Utc => "UTC".to_owned(),
        TimeKind::Floating => "none, the viewer's local time".to_owned(),
        TimeKind::Date => "none, all day".to_owned(),
    }
}

/// The repeat rule in words, or `no` for an event that does not repeat.
fn repeat_text(event: &Event) -> String {
    let Some(rule) = event.rrule.as_deref() else {
        return if event.rdates.is_empty() {
            "no".to_owned()
        } else {
            "yes, on set dates".to_owned()
        };
    };
    match recurrence::describe(rule, &event.start) {
        Some(words) if words.custom => {
            format!("{}; more rules are not shown", repeat_words(&words))
        }
        Some(words) => repeat_words(&words),
        None => "yes, with a rule this card cannot put in words".to_owned(),
    }
}

/// A simple repeat rule in English, such as `every 2 weeks on Monday, Wednesday,
/// until 2027-03-01`.
fn repeat_words(rule: &CalendarRecurrenceV1) -> String {
    let unit = match rule.freq.as_str() {
        "daily" => "day",
        "weekly" => "week",
        "monthly" => "month",
        _ => "year",
    };
    let mut text = if rule.interval <= 1 {
        format!("every {unit}")
    } else {
        format!("every {} {unit}s", rule.interval)
    };
    if !rule.by_day.is_empty() {
        let days: Vec<String> = rule.by_day.iter().map(|day| day_words(day)).collect();
        text = format!("{text} on {}", days.join(", "));
    }
    if !rule.by_month_day.is_empty() {
        let days: Vec<String> = rule.by_month_day.iter().map(i32::to_string).collect();
        text = format!("{text} on day {}", days.join(", "));
    }
    if !rule.by_month.is_empty() {
        let months: Vec<&str> = rule
            .by_month
            .iter()
            .filter_map(|month| month_name(*month))
            .collect();
        text = format!("{text} in {}", months.join(", "));
    }
    match (rule.count, rule.until.as_deref()) {
        (Some(count), _) => format!("{text}, {count} times in all"),
        (None, Some(until)) => format!("{text}, until {until}"),
        (None, None) => format!("{text}, with no end date"),
    }
}

const DAYS: [(&str, &str); 7] = [
    ("MO", "Monday"),
    ("TU", "Tuesday"),
    ("WE", "Wednesday"),
    ("TH", "Thursday"),
    ("FR", "Friday"),
    ("SA", "Saturday"),
    ("SU", "Sunday"),
];

const ORDINALS: [&str; 5] = ["first", "second", "third", "fourth", "fifth"];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn month_name(month: u32) -> Option<&'static str> {
    MONTHS
        .get(usize::try_from(month).ok()?.checked_sub(1)?)
        .copied()
}

/// One weekday of a repeat rule in words: `MO` is Monday, `2TU` the second Tuesday,
/// `-1FR` the last Friday. An entry that does not read is kept as it is.
fn day_words(entry: &str) -> String {
    let cut = entry.len().saturating_sub(2);
    let (Some(number), Some(code)) = (entry.get(..cut), entry.get(cut..)) else {
        return entry.to_owned();
    };
    let Some(name) = DAYS
        .iter()
        .find(|(day, _)| *day == code)
        .map(|(_, name)| *name)
    else {
        return entry.to_owned();
    };
    if number.is_empty() {
        return name.to_owned();
    }
    let Ok(n) = number.parse::<i32>() else {
        return entry.to_owned();
    };
    let ordinal = usize::try_from(n.unsigned_abs())
        .ok()
        .and_then(|k| ORDINALS.get(k.wrapping_sub(1)))
        .copied();
    match (n.signum(), ordinal) {
        (1, Some(word)) => format!("the {word} {name}"),
        (-1, Some("first")) => format!("the last {name}"),
        (-1, Some(word)) => format!("the {word} last {name}"),
        _ => entry.to_owned(),
    }
}

/// The reminders as minutes before or after the start or the end.
fn reminders_text(alarms: &[Alarm]) -> String {
    if alarms.is_empty() {
        return "none".to_owned();
    }
    let mut parts: Vec<String> = alarms
        .iter()
        .take(MAX_REMINDERS)
        .map(|alarm| {
            let side = if alarm.minutes_before < 0 {
                "after"
            } else {
                "before"
            };
            let anchor = if alarm.from_end {
                "the end"
            } else {
                "the start"
            };
            format!(
                "{} minutes {side} {anchor}",
                alarm.minutes_before.unsigned_abs()
            )
        })
        .collect();
    let more = alarms.len().saturating_sub(MAX_REMINDERS);
    if more > 0 {
        parts.push(format!("{more} more not shown"));
    }
    parts.join("; ")
}

/// A person as `Name <address>`, or the address alone when there is no name.
fn person_text(person: &Person) -> String {
    let email = one_line(&person.email, EMAIL_CHARS);
    match person
        .name
        .as_deref()
        .map(|name| one_line(name, NAME_CHARS))
        .filter(|name| !name.is_empty())
    {
        Some(name) if !email.is_empty() => format!("{name} <{email}>"),
        Some(name) => name,
        None => email,
    }
}

/// The guests, one line each with the answer, and a count of those left out.
fn guest_lines(guests: &[Person]) -> Vec<String> {
    if guests.is_empty() {
        return vec!["Guests: none".to_owned()];
    }
    let mut lines = vec!["Guests:".to_owned()];
    lines.extend(
        guests
            .iter()
            .take(MAX_GUESTS)
            .map(|guest| format!("- {}: {}", person_text(guest), answer_text(guest.partstat))),
    );
    let more = guests.len().saturating_sub(MAX_GUESTS);
    if more > 0 {
        lines.push(format!("({more} more guests not shown)"));
    }
    lines
}

fn answer_text(answer: PartStat) -> &'static str {
    match answer {
        PartStat::NeedsAction => "no answer yet",
        PartStat::Accepted => "accepted",
        PartStat::Declined => "declined",
        PartStat::Tentative => "tentative",
        PartStat::Delegated => "delegated",
    }
}

/// The notes with line breaks kept, tabs as spaces and other control characters
/// dropped, at most `NOTES_CHARS` characters.
fn notes_text(text: &str) -> String {
    text.chars()
        .filter_map(|ch| match ch {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            ch if ch.is_control() => None,
            ch => Some(ch),
        })
        .take(NOTES_CHARS)
        .collect()
}

// -- the calendar module -----------------------------------------------------

/// The events found, and the id and name of each calendar.
type Found = (Vec<CalendarOccurrenceV1>, Vec<(String, String)>);

/// A copy or move: the source, the target, the new event and the card rows.
type Planned = (
    CalendarV1,
    CalendarV1,
    CalendarEventDraftV1,
    Vec<(String, String)>,
);

impl CalendarMoreTools {
    /// The visible events that contain the words, as `calendar_list` lines. The
    /// calendar names are read off the async runtime.
    async fn search(&self, query: String, limit: usize) -> Result<String, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        let now = Timestamp::now();
        let (occurrences, names) =
            tokio::task::spawn_blocking(move || -> Result<Found, ToolRefusal> {
                let found = service
                    .search(&query, now)
                    .map_err(|_| ToolRefusal::Argument("query"))?;
                let names = service
                    .calendars()
                    .into_iter()
                    .map(|calendar| (calendar.id, calendar.name))
                    .collect();
                Ok((found.occurrences, names))
            })
            .await
            .map_err(|_| ToolRefusal::Unavailable)??;
        let zone = zephium_calendar::tz::viewer_zone();
        let lines: Vec<String> = occurrences
            .iter()
            .take(limit)
            .map(|occurrence| {
                let name = names
                    .iter()
                    .find(|(id, _)| *id == occurrence.calendar_id)
                    .map_or("", |(_, name)| name.as_str());
                event_line(occurrence, name, &zone)
            })
            .collect();
        Ok(if lines.is_empty() {
            "No event matches that search.".to_owned()
        } else {
            join_bounded(&lines)
        })
    }

    /// Every detail of the event `uid` in `calendar`. The calendar must be a visible
    /// one, as `calendar_list` shows it; a hidden calendar answers as not found.
    async fn details(&self, calendar: String, uid: String) -> Result<String, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        tokio::task::spawn_blocking(move || -> Result<String, ToolRefusal> {
            let shown = service
                .calendars()
                .into_iter()
                .find(|listed| listed.id == calendar)
                .ok_or(ToolRefusal::NotFound)?;
            if !shown.visible {
                return Err(ToolRefusal::NotFound);
            }
            let stored = service
                .find_by_uid(&uid)
                .into_iter()
                .find(|stored| stored.calendar_id == calendar)
                .ok_or(ToolRefusal::NotFound)?;
            Ok(details_text(&stored.event, &shown.name))
        })
        .await
        .map_err(|_| ToolRefusal::Unavailable)?
    }

    /// The calendars and the draft of a copy or move, and the card rows. No write.
    fn plan(&self, tool: &str, asked: &Transfer) -> Result<Planned, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        let (source, target) = target_calendar(tool, &service.calendars(), asked)?;
        let parts = service
            .find_by_uid(&asked.uid)
            .into_iter()
            .filter(|item| item.calendar_id == source.id)
            .map(|item| item.event)
            .collect();
        let viewer = zephium_calendar::tz::viewer_zone();
        let own = service
            .accounts()
            .into_iter()
            .find(|account| account.id == source.account_id)
            .and_then(|account| account.username)
            .unwrap_or_default();
        let (draft, series) = transfer_draft(tool, parts, asked.start.as_deref(), &viewer, &own)?;
        let mut rows = vec![
            ("Event".to_owned(), one_line(&draft.summary, NAME_CHARS)),
            ("From".to_owned(), one_line(&source.name, NAME_CHARS)),
            ("To".to_owned(), one_line(&target.name, NAME_CHARS)),
        ];
        if let Some(start) = &asked.start {
            rows.push(("New start".to_owned(), start.replace('T', " ")));
        }
        if series {
            rows.push((
                "Dates".to_owned(),
                "The series, without changes to single dates".to_owned(),
            ));
        }
        Ok((source, target, draft, rows))
    }

    /// Stores the new event, then for a move deletes the original. A failed
    /// write loses nothing.
    async fn transfer(&self, tool: &str, asked: Transfer) -> Result<ToolOutput, ToolRefusal> {
        let (source, target, draft, _) = self.plan(tool, &asked)?;
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        let op = if tool == MOVE { "move" } else { "copy" };
        let earlier = (tool == MOVE)
            .then(|| before_text(CalendarWriteTools::parts(&service, &source.id, &asked.uid)))
            .flatten();
        let created = service
            .create_event(&target.id, &draft)
            .await
            .map_err(|error| write_failed(&service, op, &target, error))?;
        let mut text = if tool == MOVE {
            "Event moved."
        } else {
            "Event copied."
        };
        let mut restore = Vec::new();
        if tool == MOVE {
            if let Err(error) = service.delete_event(&source.id, &asked.uid).await {
                // Logged there; the answer says what is stored now.
                let _ = write_failed(&service, "move_delete", &source, error);
                text =
                    "The event is there twice: it was copied, but the original could not be deleted.";
            } else if let Some(ics) = earlier {
                restore.push((source.id.clone(), asked.uid.clone(), ics, None));
            }
        }
        crate::calendar::ask_changed(&self.app);
        // A move that cannot bring the original back must not delete the copy.
        let lost = tool == MOVE && restore.is_empty() && text == "Event moved.";
        let undo = if lost {
            None
        } else {
            undo_after(&service, vec![(created.calendar_id, created.uid)], restore)
        };
        Ok(ToolOutput {
            content: text.to_owned(),
            undo,
        })
    }

    /// The name of `calendar`, for the card. A calendar that does not exist is not found.
    async fn calendar_name(&self, calendar: String) -> Result<String, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        tokio::task::spawn_blocking(move || -> Result<String, ToolRefusal> {
            service
                .calendars()
                .into_iter()
                .find(|listed| listed.id == calendar)
                .map(|listed| listed.name)
                .ok_or(ToolRefusal::NotFound)
        })
        .await
        .map_err(|_| ToolRefusal::Unavailable)?
    }

    /// Shows or hides `calendar` and tells the frame. The calendar must exist.
    async fn set_visible(&self, calendar: String, visible: bool) -> Result<String, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        tokio::task::spawn_blocking(move || -> Result<(), ToolRefusal> {
            let known = service
                .calendars()
                .iter()
                .any(|listed| listed.id == calendar);
            if !known {
                return Err(ToolRefusal::NotFound);
            }
            service
                .set_visible(&calendar, visible)
                .map_err(|error| match error {
                    CalendarError::NotFound => ToolRefusal::NotFound,
                    _ => ToolRefusal::Unavailable,
                })
        })
        .await
        .map_err(|_| ToolRefusal::Unavailable)??;
        crate::calendar::ask_changed(&self.app);
        let text = if visible {
            "The calendar is now shown."
        } else {
            "The calendar is now hidden."
        };
        Ok(text.to_owned())
    }

    /// Refreshes every calendar now and says how many accounts worked and failed.
    async fn sync(&self) -> Result<String, ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        let report = service.sync_all().await;
        let (worked, failed) =
            tokio::task::spawn_blocking(move || sync_counts(&service.calendars(), &report))
                .await
                .map_err(|_| ToolRefusal::Unavailable)?;
        crate::calendar::ask_changed(&self.app);
        if worked + failed == 0 {
            return Ok("No account has a calendar to sync.".to_owned());
        }
        Ok(format!(
            "Sync finished. Accounts that worked: {worked}. Accounts that failed: {failed}."
        ))
    }
}

impl AppTools for CalendarMoreTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            let mut preview = check(&request.name, &request.args)?;
            if request.name == COPY || request.name == MOVE {
                let asked = parse_transfer(&request.name, &request.args)?;
                preview.rows = self.plan(&request.name, &asked)?.3;
            }
            if request.name == SHOW {
                let (calendar, visible) = parse_show(&request.args)?;
                let name = self.calendar_name(calendar).await?;
                preview.rows = vec![
                    ("Calendar".to_owned(), one_line(&name, NAME_CHARS)),
                    ("Visible".to_owned(), yes_no(visible).to_owned()),
                ];
            }
            Ok(preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            check(&request.name, &request.args)?;
            let content = match request.name.as_str() {
                COPY | MOVE => {
                    let asked = parse_transfer(&request.name, &request.args)?;
                    return self.transfer(&request.name, asked).await;
                }
                SEARCH => {
                    let (query, limit) = parse_search(&request.args)?;
                    self.search(query, limit).await?
                }
                DETAILS => {
                    let (calendar, uid) = parse_details(&request.args)?;
                    self.details(calendar, uid).await?
                }
                SHOW => {
                    let (calendar, visible) = parse_show(&request.args)?;
                    self.set_visible(calendar, visible).await?
                }
                SYNC => {
                    parse_sync(&request.args)?;
                    self.sync().await?
                }
                _ => return Err(ToolRefusal::Invalid),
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
    use zephium_calendar::api::CalendarSyncOutcomeV1;
    use zephium_calendar::jiff::civil::{Date, DateTime};
    use zephium_calendar::jiff::tz::TimeZone;
    use zephium_calendar::model::{EventKind, EventStatus};

    fn event() -> Event {
        Event {
            uid: "uid-9".to_owned(),
            summary: "Dentist".to_owned(),
            description: "Bring the card.".to_owned(),
            location: "Main Street 1".to_owned(),
            start: EventTime::utc("2026-12-07T08:00:00Z".parse().unwrap()),
            end: EventTime::utc("2026-12-07T09:00:00Z".parse().unwrap()),
            status: EventStatus::Confirmed,
            kind: EventKind::Default,
            organizer: None,
            attendees: Vec::new(),
            alarms: Vec::new(),
            url: None,
            sequence: 0,
            rrule: None,
            rdates: Vec::new(),
            exdates: Vec::new(),
            recurrence_id: None,
            overrides: Vec::new(),
        }
    }

    fn person(email: &str, name: Option<&str>, partstat: PartStat) -> Person {
        Person {
            email: email.to_owned(),
            name: name.map(str::to_owned),
            partstat,
        }
    }

    #[test]
    fn a_search_takes_words_and_a_limit_of_one_to_thirty() {
        assert_eq!(
            parse_search(&json!({"query": "dentist"})),
            Ok(("dentist".to_owned(), 10))
        );
        assert_eq!(
            parse_search(&json!({"query": "dentist", "limit": 30})),
            Ok(("dentist".to_owned(), 30))
        );
        for limit in [0, 31] {
            assert_eq!(
                parse_search(&json!({"query": "x", "limit": limit})),
                Err(ToolRefusal::Argument("limit")),
                "limit {limit}"
            );
        }
        assert_eq!(
            parse_search(&json!({})),
            Err(ToolRefusal::Argument("query"))
        );
        for bad in ["", "   ", "line\nbreak"] {
            assert_eq!(
                parse_search(&json!({"query": bad})),
                Err(ToolRefusal::Argument("query")),
                "{bad:?}"
            );
        }
        let long = "q".repeat(MAX_QUERY + 1);
        assert_eq!(
            parse_search(&json!({"query": long})),
            Err(ToolRefusal::Argument("query"))
        );
        assert_eq!(
            parse_search(&json!({"query": "x", "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_details_call_names_a_calendar_and_a_uid() {
        assert_eq!(
            parse_details(&json!({"calendar": "cal-1", "uid": "uid-9"})),
            Ok(("cal-1".to_owned(), "uid-9".to_owned()))
        );
        assert_eq!(
            parse_details(&json!({})),
            Err(ToolRefusal::Argument("calendar"))
        );
        assert_eq!(
            parse_details(&json!({"calendar": "cal-1"})),
            Err(ToolRefusal::Argument("uid"))
        );
        assert_eq!(
            parse_details(&json!({"calendar": "cal\t1", "uid": "uid-9"})),
            Err(ToolRefusal::Argument("calendar"))
        );
        let longest = "u".repeat(MAX_UID);
        assert!(parse_details(&json!({"calendar": "cal-1", "uid": longest})).is_ok());
        let too_long = "u".repeat(MAX_UID + 1);
        assert_eq!(
            parse_details(&json!({"calendar": "cal-1", "uid": too_long})),
            Err(ToolRefusal::Argument("uid"))
        );
        assert_eq!(
            parse_details(&json!({"calendar": "cal-1", "uid": "uid-9", "x": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_previews_are_looks_that_change_nothing() {
        let search = check(SEARCH, &json!({"query": "dentist"})).unwrap();
        assert_eq!(search.label, "Search calendar events");
        assert_eq!(search.rows, [("Most results".to_owned(), "10".to_owned())]);
        assert_eq!(search.items, 0);
        let details = check(DETAILS, &json!({"calendar": "cal-1", "uid": "uid-9"})).unwrap();
        assert_eq!(details.label, "Show an event's details");
        assert!(details.rows.is_empty());
        assert_eq!(details.items, 0);
        assert_eq!(
            check("calendar_delete", &json!({})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn every_tool_is_closed_calendar_with_its_class() {
        for tool in tool_specs() {
            let name = tool.def.name.as_str();
            assert_eq!(tool.source, Source::Calendar, "{name}");
            let class = if [SHOW, SYNC, COPY, MOVE].contains(&name) {
                Risk::Change
            } else {
                Risk::ReadPrivate
            };
            assert_eq!(tool.risk, class, "{name}");
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
            let length = tool.def.description.chars().count();
            assert!((20..=400).contains(&length), "{name}");
        }
    }

    #[test]
    fn every_row_of_this_file_is_outside_too() {
        let rows: Vec<_> = ROWS
            .iter()
            .map(|row| (row.group, row.action, row.inner, row.outside))
            .collect();
        assert_eq!(
            rows,
            [
                ("calendar_manage", "copy", "calendar_copy", true),
                ("calendar_manage", "move", "calendar_move", true),
                ("calendar_find", "search", "calendar_search", true),
                ("calendar_find", "details", "calendar_event", true),
                ("calendar_manage", "show", "calendar_show", true),
                ("calendar_manage", "sync", "calendar_sync", true),
            ]
        );
    }

    #[test]
    fn a_show_call_names_a_calendar_and_a_visibility() {
        assert_eq!(
            parse_show(&json!({"calendar": "cal-1", "visible": false})),
            Ok(("cal-1".to_owned(), false))
        );
        assert_eq!(
            parse_show(&json!({"calendar": "cal-1", "visible": true})),
            Ok(("cal-1".to_owned(), true))
        );
        assert_eq!(
            parse_show(&json!({"visible": true})),
            Err(ToolRefusal::Argument("calendar"))
        );
        assert_eq!(
            parse_show(&json!({"calendar": "cal-1"})),
            Err(ToolRefusal::Argument("visible"))
        );
        for bad in [json!("yes"), json!(1), json!(null)] {
            assert_eq!(
                parse_show(&json!({"calendar": "cal-1", "visible": bad})),
                Err(ToolRefusal::Argument("visible")),
                "{bad}"
            );
        }
        assert_eq!(
            parse_show(&json!({"calendar": "cal\n1", "visible": true})),
            Err(ToolRefusal::Argument("calendar"))
        );
        assert_eq!(
            parse_show(&json!({"calendar": "cal-1", "visible": true, "x": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_sync_call_takes_no_argument() {
        assert_eq!(parse_sync(&json!({})), Ok(()));
        assert_eq!(parse_sync(&json!(null)), Ok(()));
        assert_eq!(parse_sync(&json!({"now": true})), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn show_and_sync_are_changes_of_one_item() {
        let hide = check(SHOW, &json!({"calendar": "cal-1", "visible": false})).unwrap();
        assert_eq!(hide.label, "Hide a calendar");
        assert_eq!(hide.items, 1);
        let show = check(SHOW, &json!({"calendar": "cal-1", "visible": true})).unwrap();
        assert_eq!(show.label, "Show a calendar");
        assert_eq!(show.items, 1);
        let sync = check(SYNC, &json!({})).unwrap();
        assert_eq!(sync.label, "Sync all calendars");
        assert_eq!(sync.items, 1);
        assert_eq!(
            check(SYNC, &json!({"now": true})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            check(SHOW, &json!({"calendar": "cal-1"})),
            Err(ToolRefusal::Argument("visible"))
        );
    }

    fn calendar(id: &str, account: &str) -> CalendarV1 {
        CalendarV1 {
            id: id.to_owned(),
            account_id: account.to_owned(),
            url: String::new(),
            name: id.to_owned(),
            color: None,
            read_only: false,
            visible: true,
        }
    }

    fn outcome(calendar_id: &str, error: Option<CalendarError>) -> CalendarSyncOutcomeV1 {
        CalendarSyncOutcomeV1 {
            calendar_id: calendar_id.to_owned(),
            error,
        }
    }

    #[test]
    fn a_sync_counts_each_account_once_and_one_failed_calendar_fails_it() {
        let calendars = vec![
            calendar("c1", "a1"),
            calendar("c2", "a1"),
            calendar("c3", "a2"),
            calendar("c4", "a3"),
        ];
        let report = CalendarSyncReportV1 {
            outcomes: vec![
                outcome("c1", None),
                outcome("c2", None),
                outcome("c3", Some(CalendarError::NotFound)),
                outcome("c4", None),
                outcome("c1", None),
            ],
        };
        // a1 worked (both calendars), a2 failed, a3 worked.
        assert_eq!(sync_counts(&calendars, &report), (2, 1));
        let partly = CalendarSyncReportV1 {
            outcomes: vec![
                outcome("c1", None),
                outcome("c2", Some(CalendarError::NotFound)),
            ],
        };
        assert_eq!(sync_counts(&calendars, &partly), (0, 1));
        let unknown = CalendarSyncReportV1 {
            outcomes: vec![outcome("gone", None)],
        };
        assert_eq!(sync_counts(&calendars, &unknown), (0, 0));
        assert_eq!(sync_counts(&[], &CalendarSyncReportV1::default()), (0, 0));
    }

    #[test]
    fn a_plain_event_shows_each_detail_on_its_own_line() {
        let text = details_text(&event(), "Work");
        for line in [
            "Title: Dentist",
            "Calendar: Work",
            "Status: confirmed",
            "Start: 2026-12-07 08:00",
            "End: 2026-12-07 09:00",
            "Time zone: UTC",
            "Place: Main Street 1",
            "Online link: no",
            "Repeats: no",
            "Reminders: none",
            "Guests: none",
            "Notes:\nBring the card.",
        ] {
            assert!(text.contains(line), "{line} is missing from {text}");
        }
    }

    #[test]
    fn a_zoned_event_names_its_zone_and_a_whole_day_one_has_no_zone() {
        let mut timed = event();
        timed.start = EventTime {
            kind: TimeKind::Zoned(TimeZone::get("Europe/Berlin").unwrap()),
            local: "2026-12-07T09:00:00".parse::<DateTime>().unwrap(),
        };
        timed.end = EventTime {
            kind: TimeKind::Zoned(TimeZone::get("Europe/Berlin").unwrap()),
            local: "2026-12-07T10:00:00".parse::<DateTime>().unwrap(),
        };
        let text = details_text(&timed, "Work");
        assert!(text.contains("Start: 2026-12-07 09:00\n"), "{text}");
        assert!(text.contains("Time zone: Europe/Berlin\n"), "{text}");

        let mut whole_day = event();
        whole_day.start = EventTime::date("2026-12-07".parse::<Date>().unwrap());
        whole_day.end = EventTime::date("2026-12-08".parse::<Date>().unwrap());
        let text = details_text(&whole_day, "Home");
        assert!(text.contains("Start: 2026-12-07\n"), "{text}");
        assert!(
            text.contains("End: 2026-12-08 (the day after the last day)\n"),
            "{text}"
        );
        assert!(text.contains("Time zone: none, all day\n"), "{text}");
    }

    #[test]
    fn an_online_link_is_only_yes_or_no_and_the_link_itself_is_not_shown() {
        let mut meeting = event();
        meeting.url = Some("https://example.com/meet/abc".to_owned());
        let text = details_text(&meeting, "Work");
        assert!(text.contains("Online link: yes\n"), "{text}");
        assert!(!text.contains("example.com"), "{text}");
    }

    #[test]
    fn a_repeat_rule_is_read_in_words() {
        let words = |rule: &str| {
            repeat_text(&Event {
                rrule: Some(rule.to_owned()),
                ..event()
            })
        };
        assert_eq!(
            words("FREQ=WEEKLY;BYDAY=MO,WE"),
            "every week on Monday, Wednesday, with no end date"
        );
        assert_eq!(
            words("FREQ=MONTHLY;BYDAY=2TU"),
            "every month on the second Tuesday, with no end date"
        );
        assert_eq!(
            words("FREQ=WEEKLY;BYDAY=-1FR"),
            "every week on the last Friday, with no end date"
        );
        assert_eq!(
            words("FREQ=WEEKLY;INTERVAL=2;COUNT=5"),
            "every 2 weeks, 5 times in all"
        );
        assert_eq!(
            words("FREQ=YEARLY;BYMONTH=3,12;UNTIL=20270301"),
            "every year in March, December, until 2027-03-01"
        );
        assert_eq!(
            words("FREQ=WEEKLY;BYSETPOS=1"),
            "every week, with no end date; more rules are not shown"
        );
        assert_eq!(
            words("FREQ=HOURLY"),
            "yes, with a rule this card cannot put in words"
        );
        let on_dates = repeat_text(&Event {
            rdates: vec![EventTime::date("2026-12-09".parse::<Date>().unwrap())],
            ..event()
        });
        assert_eq!(on_dates, "yes, on set dates");
    }

    #[test]
    fn weekday_entries_read_as_days_with_their_position() {
        assert_eq!(day_words("MO"), "Monday");
        assert_eq!(day_words("2TU"), "the second Tuesday");
        assert_eq!(day_words("-1FR"), "the last Friday");
        assert_eq!(day_words("-2FR"), "the second last Friday");
        assert_eq!(day_words("5SA"), "the fifth Saturday");
        assert_eq!(day_words("9SA"), "9SA");
    }

    #[test]
    fn reminders_are_minutes_before_or_after_the_start_or_end() {
        let alarm = |minutes_before: i64, from_end: bool| Alarm {
            minutes_before,
            from_end,
            action: "DISPLAY".to_owned(),
        };
        assert_eq!(reminders_text(&[]), "none");
        assert_eq!(
            reminders_text(&[alarm(15, false), alarm(-10, true)]),
            "15 minutes before the start; 10 minutes after the end"
        );
        let many: Vec<Alarm> = (0..12).map(|minutes| alarm(minutes, false)).collect();
        assert!(reminders_text(&many).ends_with("; 2 more not shown"));
    }

    #[test]
    fn guests_show_their_answer_and_a_long_list_is_counted() {
        let guests = vec![
            person("ana@example.com", Some("Ana"), PartStat::Accepted),
            person("bo@example.com", None, PartStat::NeedsAction),
        ];
        assert_eq!(
            guest_lines(&guests),
            [
                "Guests:",
                "- Ana <ana@example.com>: accepted",
                "- bo@example.com: no answer yet",
            ]
        );
        let many: Vec<Person> = (0..31)
            .map(|index| person(&format!("g{index}@example.com"), None, PartStat::Declined))
            .collect();
        let lines = guest_lines(&many);
        assert_eq!(lines.len(), 1 + MAX_GUESTS + 1);
        assert_eq!(lines.last().unwrap(), "(1 more guests not shown)");
    }

    #[test]
    fn notes_keep_their_lines_and_stop_at_four_thousand_characters() {
        assert_eq!(notes_text("a\tb\r\nc\u{7}d"), "a b\ncd");
        assert_eq!(notes_text(&"é".repeat(5_000)).chars().count(), NOTES_CHARS);
    }

    #[test]
    fn a_long_event_stays_within_the_result_bound() {
        let mut long = event();
        long.description = "é".repeat(10_000);
        let name = "N".repeat(100);
        long.attendees = (0..200)
            .map(|index| {
                person(
                    &format!("guest{index}@example.com"),
                    Some(name.as_str()),
                    PartStat::Tentative,
                )
            })
            .collect();
        let text = details_text(&long, &"W".repeat(500));
        assert!(text.len() <= MAX_RESULT_BYTES, "{} bytes", text.len());
        let notes = text.split("\nNotes:\n").nth(1).unwrap();
        assert_eq!(notes.chars().count(), NOTES_CHARS);
    }

    fn transfer(to: Option<&str>) -> Transfer {
        Transfer {
            calendar: "a".to_owned(),
            uid: "uid-9".to_owned(),
            to: to.map(str::to_owned),
            start: None,
        }
    }

    #[test]
    fn a_move_needs_a_target_and_takes_no_start() {
        let base = json!({"calendar": "a", "uid": "uid-9"});
        assert_eq!(parse_transfer(COPY, &base), Ok(transfer(None)));
        assert_eq!(
            parse_transfer(MOVE, &base),
            Err(ToolRefusal::Argument("to_calendar"))
        );
        assert_eq!(
            parse_transfer(
                MOVE,
                &json!({"calendar": "a", "uid": "u", "to_calendar": "b", "start": "2026-12-09"})
            ),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn read_only_calendars_and_the_same_calendar_are_refused() {
        let mut list = vec![calendar("a", "x"), calendar("b", "x"), calendar("r", "x")];
        list[2].read_only = true;
        let to = |tool, asked: &Transfer| target_calendar(tool, &list, asked).map(|(_, t)| t.id);
        assert_eq!(to(MOVE, &transfer(Some("b"))), Ok("b".to_owned()));
        assert_eq!(to(COPY, &transfer(None)), Ok("a".to_owned()));
        for tool in [MOVE, COPY] {
            assert_eq!(
                to(tool, &transfer(Some("r"))),
                Err(ToolRefusal::Argument("to_calendar"))
            );
        }
        assert_eq!(
            to(MOVE, &transfer(Some("a"))),
            Err(ToolRefusal::Argument("to_calendar"))
        );
        let from_read_only = Transfer {
            calendar: "r".to_owned(),
            ..transfer(Some("b"))
        };
        assert_eq!(
            to(MOVE, &from_read_only),
            Err(ToolRefusal::Argument("calendar"))
        );
        assert_eq!(to(COPY, &from_read_only), Ok("b".to_owned()));
    }

    #[test]
    fn a_copy_keeps_the_length_and_guests_and_series_moves_are_refused() {
        let draft = |tool, event: Event, start| {
            transfer_draft(tool, vec![event], start, &TimeZone::UTC, "me@example.com")
                .map(|(draft, _)| draft)
        };
        let copy = draft(COPY, event(), Some("2026-12-09T10:00")).unwrap();
        assert_eq!(
            (copy.start.as_str(), copy.end.as_str()),
            ("2026-12-09T10:00:00Z", "2026-12-09T11:00:00Z")
        );
        let mut guests = event();
        guests.attendees = vec![person("a@example.com", None, PartStat::Accepted)];
        assert_eq!(draft(COPY, guests, None).err(), Some(MEETING));
        let mut series = event();
        series.rrule = Some("FREQ=WEEKLY;BYDAY=MO".to_owned());
        assert_eq!(draft(MOVE, series.clone(), None).err(), Some(SERIES_MOVE));
        let copy = draft(COPY, series, Some("2026-12-08T08:00")).unwrap();
        assert_eq!(copy.rrule.as_deref(), Some("FREQ=WEEKLY;BYDAY=TU"));
    }

    #[test]
    fn an_own_organizer_is_copied_and_moved_but_another_person_is_refused() {
        for (organizer, own) in [
            ("Me@Example.com", true),
            ("abc123@group.calendar.google.com", true),
            ("boss@example.com", false),
        ] {
            let mut organized = event();
            organized.organizer = Some(person(organizer, None, PartStat::Accepted));
            for tool in [COPY, MOVE] {
                let parts = vec![organized.clone()];
                let found = transfer_draft(tool, parts, None, &TimeZone::UTC, "me@example.com");
                assert_eq!(found.is_ok(), own, "{tool} {organizer}");
            }
        }
    }
}
