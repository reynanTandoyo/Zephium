//! Calendar writes for Ask Zephium (T-586): `calendar_create`,
//! `calendar_update` and `calendar_delete`, through the calendar module's own
//! service functions. A new event has no attendees (there is no such argument,
//! and an unknown key is refused), so no invitation leaves this computer; it may
//! repeat (`calendar_series`). A repeating event is edited or deleted only with a
//! `scope` of one date or all; one with guests never (the invitation tools).
//! Answering an invitation (`calendar_respond`) needs the `invitation_id` that
//! reading the mail's invitation gives (`mail_find` with action `invitation`).
//! A stored event does not keep the invitation message, so an answer is never
//! built from the calendar alone (see the note on T-586).

use std::sync::Arc;

use serde_json::{json, Value};
use zephium_calendar::api::{
    CalendarAccountKindV1, CalendarEventDraftV1, CalendarPersonV1, CalendarRecurrenceV1,
};
use zephium_calendar::jiff::civil::{Date, DateTime};
use zephium_calendar::jiff::tz::TimeZone;
use zephium_calendar::jiff::{Span, Timestamp};
use zephium_calendar::model::{Event, EventTime, TimeKind};
use zephium_calendar::CalendarError;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{
    calendar_change, CalendarBefore, CalendarCreated, CalendarRestorer, UndoAction,
};

use super::calendar_series::{
    date_count, first_dates, has_guests, merge_parts, occurrence_on, parse_repeat, repeat_schema,
    repeat_words, repeats, shifted_rule, shifted_start,
};
use super::common::{feature_gate, one_line, private_now, spec};

const CREATE: &str = "calendar_create";
const UPDATE: &str = "calendar_update";
const DELETE: &str = "calendar_delete";
const RESPOND: &str = "calendar_respond";
const MAX_TITLE: usize = 200;
const MAX_LOCATION: usize = 200;
const MAX_NOTES: usize = 2_000;
const MAX_ID: usize = 64;
pub(super) const MAX_UID: usize = 255;
/// Longest event with times, in days.
const MAX_DAYS: i64 = 14;
/// Longest all-day event, in days, counting its first and its last day.
const MAX_ALL_DAYS: i64 = 60;
/// Starts the last line of a create answer, which names the new event as
/// `[calendar, uid]`, with `true` after them for a series. The MCP server cuts it off and keeps it for Undo.
const CREATED_REF: &str = "event-ref: ";
const REMINDERS: [u32; 6] = [0, 5, 10, 15, 30, 60];

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "calendar_change",
        action: "create",
        inner: "calendar_create",
        outside: true,
    },
    Row {
        group: "calendar_change",
        action: "update",
        inner: "calendar_update",
        outside: true,
    },
    Row {
        group: "calendar_delete",
        action: "event",
        inner: "calendar_delete",
        outside: true,
    },
    Row {
        group: "calendar_invite",
        action: "respond",
        inner: "calendar_respond",
        outside: true,
    },
];

pub(crate) struct CalendarWriteTools {
    app: tauri::AppHandle,
}

impl CalendarWriteTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

// -- pure parts --------------------------------------------------------------

/// A strict local `YYYY-MM-DDTHH:MM`.
pub(super) fn parse_local(text: &str) -> Option<DateTime> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 16
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| matches!(i, 4 | 7 | 10 | 13) || b.is_ascii_digit());
    if !shaped {
        return None;
    }
    format!("{text}:00").parse::<DateTime>().ok()
}

/// A strict `YYYY-MM-DD`.
pub(super) fn parse_day(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shaped {
        return None;
    }
    text.parse::<Date>().ok()
}

/// The instant of a wall-clock time in `zone`. A time the zone skips (a clock
/// change) is refused rather than shifted without the person knowing.
fn instant(dt: DateTime, zone: &TimeZone) -> Option<Timestamp> {
    let zoned = dt.to_zoned(zone.clone()).ok()?;
    (zoned.datetime() == dt).then(|| zoned.timestamp())
}

/// The span between two wall-clock times, checked in `zone`: the end is after
/// the start and at most 14 days later.
fn span_ok(start: DateTime, end: DateTime, zone: &TimeZone) -> bool {
    let (Some(from), Some(to)) = (instant(start, zone), instant(end, zone)) else {
        return false;
    };
    let seconds = to.as_second() - from.as_second();
    seconds > 0 && seconds <= MAX_DAYS * 86_400
}

/// An all-day event runs from `first` to `last`, both days included, and lasts
/// at most `MAX_ALL_DAYS` days.
fn all_day_ok(first: Date, last: Date) -> bool {
    let longest = first.checked_add(Span::new().days(MAX_ALL_DAYS - 1));
    last >= first && longest.is_ok_and(|longest| last <= longest)
}

/// The times of a new event from its `start` and `end`. Two plain days make an
/// all-day event, the end day included; two local times a timed one. A day with
/// a time is refused, and so is a span that is reversed or too long.
fn when_of(args: &Value, zone: &TimeZone) -> Result<When, ToolRefusal> {
    let text = |key: &'static str| {
        args.get(key)
            .and_then(Value::as_str)
            .ok_or(ToolRefusal::Argument(key))
    };
    let (start, end) = (text("start")?, text("end")?);
    if let Some(first) = parse_day(start) {
        let last = parse_day(end).ok_or(ToolRefusal::Argument("end"))?;
        if !all_day_ok(first, last) {
            return Err(ToolRefusal::Invalid);
        }
        return Ok(When::AllDay { first, last });
    }
    let start = parse_local(start).ok_or(ToolRefusal::Argument("start"))?;
    let end = parse_local(end).ok_or(ToolRefusal::Argument("end"))?;
    if !span_ok(start, end, zone) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(When::Timed { start, end })
}

fn text_arg(args: &Value, key: &'static str, max: usize) -> Result<Option<String>, ToolRefusal> {
    opt_str_arg(args, key, max).map_err(|_| ToolRefusal::Argument(key))
}

fn id_arg(args: &Value, key: &'static str, max: usize) -> Result<Option<String>, ToolRefusal> {
    let id = text_arg(args, key, max)?;
    match id {
        Some(id) if id.chars().any(char::is_control) => Err(ToolRefusal::Argument(key)),
        other => Ok(other),
    }
}

/// When a new event takes place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum When {
    Timed {
        start: DateTime,
        end: DateTime,
    },
    /// From `first` to `last`, both days included (one day when they are equal).
    AllDay {
        first: Date,
        last: Date,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CreateArgs {
    pub(super) title: String,
    pub(super) when: When,
    pub(super) calendar: Option<String>,
    pub(super) location: String,
    pub(super) notes: String,
    pub(super) reminder: Option<u32>,
    pub(super) repeat: Option<CalendarRecurrenceV1>,
}

pub(super) fn parse_create(args: &Value, zone: &TimeZone) -> Result<CreateArgs, ToolRefusal> {
    // `attendees`, `rrule` and every other unknown key end here.
    if !only_keys(
        args,
        &[
            "title",
            "start",
            "end",
            "date",
            "calendar",
            "location",
            "notes",
            "reminder_minutes",
            "repeat",
        ],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let title = one_line(
        &str_arg(args, "title", MAX_TITLE).ok_or(ToolRefusal::Argument("title"))?,
        MAX_TITLE,
    );
    if title.is_empty() {
        return Err(ToolRefusal::Argument("title"));
    }
    let has = |key: &str| !matches!(args.get(key), None | Some(Value::Null));
    let when = match (has("date"), has("start"), has("end")) {
        (true, false, false) => {
            let day = args
                .get("date")
                .and_then(Value::as_str)
                .and_then(parse_day)
                .ok_or(ToolRefusal::Argument("date"))?;
            When::AllDay {
                first: day,
                last: day,
            }
        }
        (false, true, true) => when_of(args, zone)?,
        _ => return Err(ToolRefusal::Invalid),
    };
    let reminder = match args.get("reminder_minutes") {
        None | Some(Value::Null) => None,
        Some(_) => {
            let minutes = uint_arg(args, "reminder_minutes", 0, 60)
                .ok_or(ToolRefusal::Argument("reminder_minutes"))?;
            let minutes =
                u32::try_from(minutes).map_err(|_| ToolRefusal::Argument("reminder_minutes"))?;
            if !REMINDERS.contains(&minutes) {
                return Err(ToolRefusal::Argument("reminder_minutes"));
            }
            Some(minutes)
        }
    };
    let repeat = match args.get("repeat") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let first = match &when {
                When::Timed { start, .. } => start.date(),
                When::AllDay { first, .. } => *first,
            };
            Some(parse_repeat(value, first)?)
        }
    };
    Ok(CreateArgs {
        repeat,
        title,
        when,
        calendar: id_arg(args, "calendar", MAX_ID)?,
        location: text_arg(args, "location", MAX_LOCATION)?
            .map(|text| one_line(&text, MAX_LOCATION))
            .unwrap_or_default(),
        notes: text_arg(args, "notes", MAX_NOTES)?.unwrap_or_default(),
        reminder,
    })
}

/// A draft time: `YYYY-MM-DDTHH:MM:SS` wall clock.
fn wall_text(dt: DateTime) -> String {
    dt.strftime("%Y-%m-%dT%H:%M:%S").to_string()
}

pub(super) fn create_draft(args: &CreateArgs, zone_name: Option<&str>) -> CalendarEventDraftV1 {
    let (start, end, all_day, tzid) = match &args.when {
        When::Timed { start, end } => (
            wall_text(*start),
            wall_text(*end),
            false,
            zone_name.map(str::to_owned),
        ),
        When::AllDay { first, last } => {
            // The end of an all-day event is the day after its last one.
            let next = last.checked_add(Span::new().days(1)).unwrap_or(*last);
            (
                first.strftime("%Y-%m-%d").to_string(),
                next.strftime("%Y-%m-%d").to_string(),
                true,
                None,
            )
        }
    };
    CalendarEventDraftV1 {
        summary: args.title.clone(),
        description: args.notes.clone(),
        location: args.location.clone(),
        start,
        end,
        all_day,
        tzid,
        rrule: None,
        reminders: args.reminder.into_iter().collect(),
        recurrence: args.repeat.clone(),
        url: None,
        online_meeting: None,
        kind: None,
        attendees: None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Scope {
    One,
    All,
}

/// Which dates of a repeating event a call is about.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Asked {
    pub(super) scope: Option<Scope>,
    pub(super) date: Option<Date>,
}

fn parse_asked(args: &Value) -> Result<Asked, ToolRefusal> {
    let scope = match args.get("scope") {
        None | Some(Value::Null) => None,
        Some(value) => Some(match value.as_str() {
            Some("one") => Scope::One,
            Some("all") => Scope::All,
            _ => return Err(ToolRefusal::Argument("scope")),
        }),
    };
    let date = match args.get("date") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .and_then(parse_day)
                .ok_or(ToolRefusal::Argument("date"))?,
        ),
    };
    Ok(Asked { scope, date })
}

/// What an update or a deletion works on.
#[derive(Debug)]
pub(super) enum Target {
    /// An event that does not repeat.
    Single(Event),
    /// One date of a series.
    One {
        recurrence_id: String,
        date: Date,
        event: Event,
    },
    /// The series; `shown` is the occurrence new times are meant for.
    All {
        master: Event,
        shown: Option<Box<Event>>,
    },
}

impl Target {
    fn summary(&self) -> &str {
        match self {
            Self::Single(event) | Self::One { event, .. } => &event.summary,
            Self::All { master, .. } => &master.summary,
        }
    }
}

/// The target among the stored `parts` of a uid. `moves` is true when the call
/// gives new times, which for a series need the date they are meant for.
pub(super) fn target_of(
    parts: Vec<Event>,
    asked: Asked,
    moves: bool,
    viewer: &TimeZone,
) -> Result<Target, ToolRefusal> {
    let mut parts = merge_parts(parts);
    if parts.is_empty() {
        return Err(ToolRefusal::NotFound);
    }
    if has_guests(&parts) {
        return Err(ToolRefusal::Invalid);
    }
    if !repeats(&parts) {
        if asked.scope == Some(Scope::One) {
            return Err(ToolRefusal::Argument("scope"));
        }
        if asked.date.is_some() {
            return Err(ToolRefusal::Argument("date"));
        }
        return parts.pop().map(Target::Single).ok_or(ToolRefusal::NotFound);
    }
    match asked.scope {
        None => Err(ToolRefusal::Argument("scope")),
        Some(Scope::One) => {
            let date = asked.date.ok_or(ToolRefusal::Argument("date"))?;
            let (recurrence_id, event) = occurrence_on(&parts, date, viewer)?;
            Ok(Target::One {
                recurrence_id,
                date,
                event,
            })
        }
        Some(Scope::All) => {
            if asked.date.is_some() != moves {
                return Err(ToolRefusal::Argument("date"));
            }
            let shown = match asked.date {
                Some(date) => Some(Box::new(occurrence_on(&parts, date, viewer)?.1)),
                None => None,
            };
            match parts.pop() {
                Some(master) if master.is_recurring() && master.recurrence_id.is_none() => {
                    Ok(Target::All { master, shown })
                }
                _ => Err(ToolRefusal::Invalid),
            }
        }
    }
}

/// The draft an update writes: of the event, of the one date, or of the series.
pub(super) fn target_draft(
    target: &Target,
    update: &UpdateArgs,
    viewer: &TimeZone,
) -> Result<CalendarEventDraftV1, ToolRefusal> {
    match target {
        Target::Single(event) | Target::One { event, .. } => updated_draft(event, update, viewer),
        Target::All { master, shown } => series_draft(master, shown.as_deref(), update, viewer),
    }
}

/// The wall clock time of a draft text, without the `Z` of an instant.
fn draft_wall(text: &str) -> Option<DateTime> {
    text.trim_end_matches('Z').parse().ok()
}

fn series_draft(
    master: &Event,
    shown: Option<&Event>,
    update: &UpdateArgs,
    viewer: &TimeZone,
) -> Result<CalendarEventDraftV1, ToolRefusal> {
    let mut draft = draft_of_event(master)?;
    // Without the rule the series would become a single event.
    draft.rrule.clone_from(&master.rrule);
    if let Some(title) = &update.title {
        draft.summary.clone_from(title);
    }
    if let Some(location) = &update.location {
        draft.location.clone_from(location);
    }
    if let Some(notes) = &update.notes {
        draft.description.clone_from(notes);
    }
    let Some(shown) = shown else {
        return Ok(draft);
    };
    // Moving the start would drop the extra dates of the series.
    if !master.rdates.is_empty() {
        return Err(ToolRefusal::Invalid);
    }
    let moved = updated_draft(shown, update, viewer)?;
    let start_day = if master.start.is_date() {
        let (new_first, new_after) = parse_day(&moved.start)
            .zip(parse_day(&moved.end))
            .ok_or(ToolRefusal::Invalid)?;
        let shift = i64::from(
            shown
                .start
                .local
                .date()
                .until(new_first)
                .map_err(|_| ToolRefusal::Invalid)?
                .get_days(),
        );
        let length = i64::from(
            new_first
                .until(new_after)
                .map_err(|_| ToolRefusal::Invalid)?
                .get_days(),
        );
        if length < 1 {
            return Err(ToolRefusal::Invalid);
        }
        let start = master
            .start
            .local
            .date()
            .checked_add(Span::new().days(shift))
            .map_err(|_| ToolRefusal::Invalid)?;
        let end = start
            .checked_add(Span::new().days(length))
            .map_err(|_| ToolRefusal::Invalid)?;
        draft.start = start.strftime("%Y-%m-%d").to_string();
        draft.end = end.strftime("%Y-%m-%d").to_string();
        start
    } else {
        let (new_start, new_end) = draft_wall(&moved.start)
            .zip(draft_wall(&moved.end))
            .ok_or(ToolRefusal::Invalid)?;
        let start = shifted_start(master.start.local, shown.start.local, new_start)
            .ok_or(ToolRefusal::Invalid)?;
        let end = start
            .checked_add(new_end - new_start)
            .map_err(|_| ToolRefusal::Invalid)?;
        let write = |dt: DateTime, like: &EventTime| {
            // The draft's own times are already anchored: UTC stays UTC.
            match like.kind {
                TimeKind::Utc => Some(dt.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()),
                _ => moved_text(dt, like, viewer),
            }
        };
        draft.start = write(start, &master.start).ok_or(ToolRefusal::Invalid)?;
        draft.end = write(end, &master.end).ok_or(ToolRefusal::Invalid)?;
        start.date()
    };
    if let Some(rule) = &master.rrule {
        draft.rrule = Some(
            shifted_rule(rule, master.start.local.date(), start_day).ok_or(ToolRefusal::Invalid)?,
        );
    }
    Ok(draft)
}

/// The "Dates" row of a card.
pub(super) fn dates_text(target: &Target) -> Option<String> {
    match target {
        Target::Single(_) => None,
        Target::One { date, .. } => Some(format!("1 date: {date}")),
        Target::All { master, .. } => Some(format!("The series, {}", date_count(master))),
    }
}

/// One end of an update: a local time for a timed event, or a plain day for an
/// all-day event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Bound {
    Timed(DateTime),
    Day(Date),
}

fn parse_bound(text: &str) -> Option<Bound> {
    parse_day(text)
        .map(Bound::Day)
        .or_else(|| parse_local(text).map(Bound::Timed))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct UpdateArgs {
    pub(super) asked: Asked,
    pub(super) uid: String,
    pub(super) calendar: String,
    pub(super) title: Option<String>,
    pub(super) start: Option<Bound>,
    pub(super) end: Option<Bound>,
    pub(super) location: Option<String>,
    pub(super) notes: Option<String>,
}

fn parse_target(args: &Value) -> Result<(String, String), ToolRefusal> {
    let uid = str_arg(args, "uid", MAX_UID).ok_or(ToolRefusal::Argument("uid"))?;
    let calendar = str_arg(args, "calendar", MAX_ID).ok_or(ToolRefusal::Argument("calendar"))?;
    if uid.chars().any(char::is_control) {
        return Err(ToolRefusal::Argument("uid"));
    }
    if calendar.chars().any(char::is_control) {
        return Err(ToolRefusal::Argument("calendar"));
    }
    Ok((uid, calendar))
}

fn parse_update(args: &Value) -> Result<UpdateArgs, ToolRefusal> {
    let update = parse_changes(args)?;
    if update.title.is_none()
        && update.start.is_none()
        && update.end.is_none()
        && update.location.is_none()
        && update.notes.is_none()
    {
        return Err(ToolRefusal::Invalid);
    }
    Ok(update)
}

/// The arguments of an update, which may change no field: a meeting may change
/// its guests only.
pub(super) fn parse_changes(args: &Value) -> Result<UpdateArgs, ToolRefusal> {
    if !only_keys(
        args,
        &[
            "uid", "calendar", "title", "start", "end", "location", "notes", "scope", "date",
        ],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let (uid, calendar) = parse_target(args)?;
    let bound = |key: &'static str| -> Result<Option<Bound>, ToolRefusal> {
        match args.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value
                .as_str()
                .and_then(parse_bound)
                .map(Some)
                .ok_or(ToolRefusal::Argument(key)),
        }
    };
    let start = bound("start")?;
    let end = bound("end")?;
    if matches!(
        (start, end),
        (Some(Bound::Day(_)), Some(Bound::Timed(_))) | (Some(Bound::Timed(_)), Some(Bound::Day(_)))
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let title = match args.get("title") {
        None | Some(Value::Null) => None,
        Some(_) => {
            let title = one_line(
                &str_arg(args, "title", MAX_TITLE).ok_or(ToolRefusal::Argument("title"))?,
                MAX_TITLE,
            );
            (!title.is_empty())
                .then_some(Some(title))
                .ok_or(ToolRefusal::Argument("title"))?
        }
    };
    let update = UpdateArgs {
        asked: parse_asked(args)?,
        uid,
        calendar,
        title,
        start,
        end,
        location: text_arg(args, "location", MAX_LOCATION)?.map(|t| one_line(&t, MAX_LOCATION)),
        notes: text_arg(args, "notes", MAX_NOTES)?,
    };
    Ok(update)
}

pub(super) fn parse_delete(args: &Value) -> Result<(String, String), ToolRefusal> {
    if !only_keys(args, &["uid", "calendar", "scope", "date"]) {
        return Err(ToolRefusal::Invalid);
    }
    parse_target(args)
}

/// The names of the fields an update changes, for the card.
pub(super) fn change_names(update: &UpdateArgs) -> String {
    let mut names = Vec::new();
    if update.title.is_some() {
        names.push("title");
    }
    if update.start.is_some() {
        names.push("start");
    }
    if update.end.is_some() {
        names.push("end");
    }
    if update.location.is_some() {
        names.push("location");
    }
    if update.notes.is_some() {
        names.push("notes");
    }
    names.join(", ")
}

/// A draft is made only of a single event without guests.
fn plain_event(event: &Event) -> Result<(), ToolRefusal> {
    if event.is_recurring() || event.recurrence_id.is_some() || !event.overrides.is_empty() {
        return Err(ToolRefusal::Invalid);
    }
    if !event.attendees.is_empty() {
        return Err(ToolRefusal::Invalid);
    }
    Ok(())
}

/// A stored time as a draft writes it: a day, an instant (`...Z`) or a wall
/// clock time.
fn stored_text(time: &EventTime) -> String {
    match &time.kind {
        TimeKind::Date => time.local.strftime("%Y-%m-%d").to_string(),
        TimeKind::Utc => time.local.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(),
        TimeKind::Zoned(_) | TimeKind::Floating => wall_text(time.local),
    }
}

fn stored_zone(time: &EventTime) -> Option<TimeZone> {
    match &time.kind {
        TimeKind::Zoned(zone) => Some(zone.clone()),
        _ => None,
    }
}

/// The draft that writes `event` back as it is.
pub(super) fn draft_of_event(event: &Event) -> Result<CalendarEventDraftV1, ToolRefusal> {
    let (start_zone, end_zone) = (stored_zone(&event.start), stored_zone(&event.end));
    // A draft carries one zone for both ends.
    if start_zone
        .as_ref()
        .and_then(|z| z.iana_name().map(str::to_owned))
        != end_zone
            .as_ref()
            .and_then(|z| z.iana_name().map(str::to_owned))
    {
        return Err(ToolRefusal::Invalid);
    }
    let tzid = match &start_zone {
        Some(zone) => Some(zone.iana_name().ok_or(ToolRefusal::Invalid)?.to_owned()),
        None => None,
    };
    Ok(CalendarEventDraftV1 {
        summary: event.summary.clone(),
        description: event.description.clone(),
        location: event.location.clone(),
        start: stored_text(&event.start),
        end: stored_text(&event.end),
        all_day: event.start.is_date(),
        tzid,
        rrule: None,
        reminders: event
            .alarms
            .iter()
            .filter(|alarm| {
                alarm.action == "DISPLAY" && !alarm.from_end && alarm.minutes_before >= 0
            })
            .filter_map(|alarm| u32::try_from(alarm.minutes_before).ok())
            .collect(),
        recurrence: None,
        url: event.url.clone(),
        online_meeting: None,
        kind: None,
        attendees: None,
    })
}

/// A new wall-clock time written the way `time` is anchored. A time in a zone
/// the draft cannot express, or one the zone skips, is refused.
pub(super) fn moved_text(dt: DateTime, like: &EventTime, viewer: &TimeZone) -> Option<String> {
    match &like.kind {
        TimeKind::Date => None,
        TimeKind::Zoned(zone) => instant(dt, zone).map(|_| wall_text(dt)),
        TimeKind::Floating => instant(dt, viewer).map(|_| wall_text(dt)),
        TimeKind::Utc => instant(dt, viewer).map(|at| {
            at.to_zoned(TimeZone::UTC)
                .strftime("%Y-%m-%dT%H:%M:%SZ")
                .to_string()
        }),
    }
}

/// `event` with the changes of `update` applied to its draft. An all-day event
/// takes plain days (end day included) and keeps its days when neither is
/// given; a timed event takes local times. A new start without an end keeps the
/// event's length; a new end without a start keeps its start. The result must
/// obey the same span limits as creating.
fn updated_draft(
    event: &Event,
    update: &UpdateArgs,
    viewer: &TimeZone,
) -> Result<CalendarEventDraftV1, ToolRefusal> {
    plain_event(event)?;
    let mut draft = draft_of_event(event)?;
    if let Some(title) = &update.title {
        draft.summary.clone_from(title);
    }
    if let Some(location) = &update.location {
        draft.location.clone_from(location);
    }
    if let Some(notes) = &update.notes {
        draft.description.clone_from(notes);
    }
    if update.start.is_none() && update.end.is_none() {
        return Ok(draft);
    }
    if event.start.is_date() {
        if !event.end.is_date() {
            return Err(ToolRefusal::Invalid);
        }
        let day = |bound: Option<Bound>| match bound {
            Some(Bound::Day(day)) => Ok(Some(day)),
            Some(Bound::Timed(_)) => Err(ToolRefusal::Invalid),
            None => Ok(None),
        };
        let (start, end) = (day(update.start)?, day(update.end)?);
        let old_first = event.start.local.date();
        let old_after = event.end.local.date();
        let (first, last) = match (start, end) {
            (Some(first), Some(last)) => (first, last),
            (Some(first), None) => {
                let length = i64::from(
                    old_first
                        .until(old_after)
                        .map_err(|_| ToolRefusal::Invalid)?
                        .get_days(),
                );
                if length < 1 {
                    return Err(ToolRefusal::Invalid);
                }
                let last = first
                    .checked_add(Span::new().days(length - 1))
                    .map_err(|_| ToolRefusal::Invalid)?;
                (first, last)
            }
            (None, Some(last)) => (old_first, last),
            (None, None) => return Ok(draft),
        };
        if !all_day_ok(first, last) {
            return Err(ToolRefusal::Invalid);
        }
        let next = last
            .checked_add(Span::new().days(1))
            .map_err(|_| ToolRefusal::Invalid)?;
        draft.start = first.strftime("%Y-%m-%d").to_string();
        draft.end = next.strftime("%Y-%m-%d").to_string();
        return Ok(draft);
    }
    let timed = |bound: Option<Bound>| match bound {
        Some(Bound::Timed(dt)) => Ok(Some(dt)),
        Some(Bound::Day(_)) => Err(ToolRefusal::Invalid),
        None => Ok(None),
    };
    let (new_start, new_end) = (timed(update.start)?, timed(update.end)?);
    let length = event.end.local - event.start.local;
    let start = new_start.unwrap_or(event.start.local);
    let end = match (new_end, new_start) {
        (Some(end), _) => end,
        (None, Some(start)) => start
            .checked_add(length)
            .map_err(|_| ToolRefusal::Invalid)?,
        (None, None) => event.end.local,
    };
    let zone = stored_zone(&event.start).unwrap_or_else(|| viewer.clone());
    if !span_ok(start, end, &zone) {
        return Err(ToolRefusal::Invalid);
    }
    draft.start = moved_text(start, &event.start, viewer).ok_or(ToolRefusal::Invalid)?;
    draft.end = moved_text(end, &event.end, viewer).ok_or(ToolRefusal::Invalid)?;
    Ok(draft)
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let day_or_time = json!({"type": "string", "maxLength": 16, "description": "YYYY-MM-DDTHH:MM, or YYYY-MM-DD for all day"});
    let end = json!({"type": "string", "maxLength": 16, "description": "As start; for all day, the last day"});
    let when = "YYYY-MM-DD: a one-day event; with scope, the date it is about.";
    let target = json!({
        "uid": {"type": "string", "maxLength": MAX_UID, "description": "From calendar_find."},
        "calendar": {"type": "string", "maxLength": MAX_ID, "description": "From calendar_find."}
    });
    let mut target = target.as_object().cloned().unwrap_or_default();
    target.insert(
        "scope".into(),
        json!({"type": "string", "enum": ["one", "all"], "description": "For a repeating event: one date, or the whole series."}),
    );
    target.insert(
        "date".into(),
        json!({"type": "string", "maxLength": 10, "description": when}),
    );
    let mut update = target.clone();
    update.insert(
        "title".into(),
        json!({"type": "string", "maxLength": MAX_TITLE}),
    );
    update.insert("start".into(), day_or_time.clone());
    update.insert("end".into(), end.clone());
    update.insert(
        "location".into(),
        json!({"type": "string", "maxLength": MAX_LOCATION}),
    );
    update.insert(
        "notes".into(),
        json!({"type": "string", "maxLength": MAX_NOTES}),
    );
    vec![
        spec(
            CREATE,
            "Create one event or series without guests. Give start and end as local times, or as YYYY-MM-DD days for all day (end day included); date for one day. No invitation is sent.",
            json!({
                "title": {"type": "string", "maxLength": MAX_TITLE},
                "start": day_or_time,
                "end": end,
                "date": {"type": "string", "maxLength": 10, "description": when},
                "calendar": {"type": "string", "maxLength": MAX_ID},
                "location": {"type": "string", "maxLength": MAX_LOCATION},
                "notes": {"type": "string", "maxLength": MAX_NOTES},
                "reminder_minutes": {"type": "integer", "enum": REMINDERS, "maximum": 60},
                "repeat": repeat_schema()
            }),
            &["title"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            UPDATE,
            "Change one event without guests. Use the uid and calendar from calendar_list. Give start and end as local times, or as YYYY-MM-DD days for an all-day event (end day included). A repeating event needs scope; with all, start and end are the new times or days of the occurrence on date and the series moves with it.",
            Value::Object(update),
            &["uid", "calendar"],
            Source::Calendar,
            Risk::Change,
        ),
        spec(
            DELETE,
            "Delete one event without guests. A repeating event needs scope. This cannot be undone.",
            Value::Object(target),
            &["uid", "calendar"],
            Source::Calendar,
            Risk::Destructive,
        ),
        spec(
            RESPOND,
            "Answer a parsed calendar invitation (accept, tentative, or decline) and send the iTIP REPLY to the organizer. Get invitation_id from mail_look with action invitation; an outside AI app gets it from mail_invitation.",
            json!({
                "invitation_id": {"type": "string", "maxLength": MAX_ID, "description": "From mail_look."},
                "response": {"type": "string", "enum": ["accept", "tentative", "decline"]},
                "calendar": {"type": "string", "maxLength": MAX_ID},
                "account": {"type": "string", "maxLength": MAX_ID}
            }),
            &["invitation_id", "response"],
            Source::Calendar,
            Risk::Outward,
        ),
    ]
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RespondArgs {
    invitation_id: String,
    response: zephium_calendar::invite::Response,
    calendar: Option<String>,
    account: Option<String>,
}

fn parse_respond(args: &Value) -> Result<RespondArgs, ToolRefusal> {
    if !only_keys(args, &["invitation_id", "response", "calendar", "account"]) {
        return Err(ToolRefusal::Invalid);
    }
    let invitation_id =
        str_arg(args, "invitation_id", MAX_ID).ok_or(ToolRefusal::Argument("invitation_id"))?;
    if invitation_id.chars().any(char::is_control) {
        return Err(ToolRefusal::Argument("invitation_id"));
    }
    let response = match str_arg(args, "response", 16).as_deref() {
        Some("accept") => zephium_calendar::invite::Response::Accept,
        Some("tentative") => zephium_calendar::invite::Response::Tentative,
        Some("decline") => zephium_calendar::invite::Response::Decline,
        _ => return Err(ToolRefusal::Argument("response")),
    };
    let calendar =
        opt_str_arg(args, "calendar", MAX_ID).map_err(|_| ToolRefusal::Argument("calendar"))?;
    if calendar
        .as_deref()
        .is_some_and(|c| c.chars().any(char::is_control))
    {
        return Err(ToolRefusal::Argument("calendar"));
    }
    let account =
        opt_str_arg(args, "account", MAX_ID).map_err(|_| ToolRefusal::Argument("account"))?;
    if account
        .as_deref()
        .is_some_and(|a| a.chars().any(char::is_control))
    {
        return Err(ToolRefusal::Argument("account"));
    }
    Ok(RespondArgs {
        invitation_id,
        response,
        calendar,
        account,
    })
}

/// Validates the arguments against `zone`; no gate, no service.
pub(super) fn check(tool: &str, args: &Value, zone: &TimeZone) -> Result<(), ToolRefusal> {
    match tool {
        CREATE => parse_create(args, zone).map(|_| ()),
        UPDATE => parse_update(args).map(|_| ()),
        DELETE => parse_delete(args)
            .and_then(|_| parse_asked(args))
            .map(|_| ()),
        RESPOND => parse_respond(args).map(|_| ()),
        _ => Err(ToolRefusal::Invalid),
    }
}

pub(super) fn when_text(when: &When) -> String {
    match when {
        When::Timed { start, end } => format!(
            "{} - {}",
            start.strftime("%Y-%m-%d %H:%M"),
            end.strftime("%Y-%m-%d %H:%M")
        ),
        When::AllDay { first, last } if first == last => format!("{first} (all day)"),
        When::AllDay { first, last } => format!("{first} to {last} (all day)"),
    }
}

/// The closed word of a failure in the diagnostics line.
fn cause_word(error: CalendarError) -> &'static str {
    match error {
        CalendarError::InvalidInput => "invalid_input",
        CalendarError::TooLarge => "too_large",
        CalendarError::Limit => "limit",
        CalendarError::Parse => "parse",
        CalendarError::Network => "network",
        CalendarError::Timeout => "timeout",
        CalendarError::Insecure => "insecure",
        CalendarError::Unauthorized => "unauthorized",
        CalendarError::Forbidden => "forbidden",
        CalendarError::NotFound => "not_found",
        CalendarError::Conflict => "conflict",
        CalendarError::Server => "server",
        CalendarError::Unsupported => "unsupported",
        CalendarError::ReadOnly => "read_only",
        CalendarError::Storage => "storage",
        CalendarError::Credentials => "credentials",
    }
}

/// The kind word of the account a calendar belongs to. A calendar with no
/// account is `local`; a subscription counts as `local` too, since it has no
/// server to write to.
fn kind_word(kind: Option<CalendarAccountKindV1>) -> &'static str {
    match kind {
        Some(CalendarAccountKindV1::Google) => "google",
        Some(CalendarAccountKindV1::Microsoft) => "microsoft",
        Some(CalendarAccountKindV1::Caldav) => "caldav",
        Some(CalendarAccountKindV1::Subscription) | None => "local",
    }
}

/// The diagnostics line of a failed write. Closed words only.
fn failed_line(op: &str, kind: Option<CalendarAccountKindV1>, error: CalendarError) -> String {
    format!(
        "calendar: ask_write_failed op={op} kind={} cause={}",
        kind_word(kind),
        cause_word(error)
    )
}

/// The kind of the account `calendar` belongs to; `None` for a local one.
fn account_kind(
    service: &zephium_calendar::service::CalendarService,
    calendar: &zephium_calendar::api::CalendarV1,
) -> Option<CalendarAccountKindV1> {
    service
        .accounts()
        .into_iter()
        .find(|account| account.id == calendar.account_id)
        .map(|account| account.kind)
}

/// Logs a failed write of `calendar` and gives the refusal of it.
pub(super) fn write_failed(
    service: &zephium_calendar::service::CalendarService,
    op: &str,
    calendar: &zephium_calendar::api::CalendarV1,
    error: CalendarError,
) -> ToolRefusal {
    let line = failed_line(op, account_kind(service, calendar), error);
    crate::write_diagnostic(format_args!("{line}"));
    ToolRefusal::Unavailable
}

// -- undo --------------------------------------------------------------------

/// A stored time with its zone, for a revision.
fn revision_time(time: &EventTime) -> String {
    let zone = stored_zone(time).and_then(|zone| zone.iana_name().map(str::to_owned));
    format!("{} {}", stored_text(time), zone.unwrap_or_default())
}

fn revision_line(event: &Event) -> String {
    let mut overrides: Vec<String> = event.overrides.iter().map(revision_line).collect();
    overrides.sort();
    let mut exdates: Vec<String> = event.exdates.iter().map(revision_time).collect();
    exdates.sort();
    format!(
        "{:?}",
        (
            (&event.summary, &event.description, &event.location),
            (revision_time(&event.start), revision_time(&event.end)),
            (&event.rrule, exdates, overrides),
            event.recurrence_id.as_ref().map(revision_time),
            (event.status.as_str(), event.attendees.len()),
        )
    )
}

/// What the stored `parts` of a uid say (FNV-1a), to tell whether an event was
/// changed since. Empty when there is no event.
pub(super) fn revision(parts: &[Event]) -> String {
    if parts.is_empty() {
        return String::new();
    }
    let mut lines: Vec<String> = merge_parts(parts.to_vec())
        .iter()
        .map(revision_line)
        .collect();
    lines.sort();
    let hash = lines
        .join("\n")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// The event of `parts` as iCalendar text, when a draft can write it back whole.
pub(super) fn before_text(parts: Vec<Event>) -> Option<String> {
    let merged = merge_parts(parts);
    let [event] = merged.as_slice() else {
        return None;
    };
    let whole = event.rdates.is_empty()
        && event.attendees.is_empty()
        && draft_of_event(event).is_ok()
        && event
            .overrides
            .iter()
            .all(|item| draft_of_event(item).is_ok());
    whole.then(|| zephium_calendar::ical::serialize_event(event, Timestamp::now()))
}

/// An event before a call: calendar, uid, iCalendar text and, for one date,
/// its recurrence id.
pub(super) type Earlier = (String, String, String, Option<String>);

/// The record of a finished call, with the revisions the call left.
pub(super) fn undo_after(
    service: &zephium_calendar::service::CalendarService,
    created: Vec<(String, String)>,
    earlier: Vec<Earlier>,
) -> Option<UndoAction> {
    let now =
        |calendar: &str, uid: &str| revision(&CalendarWriteTools::parts(service, calendar, uid));
    let delete = created
        .into_iter()
        .map(|(calendar, uid)| {
            let left = now(&calendar, &uid);
            (!left.is_empty()).then_some((calendar, uid, left))
        })
        .collect::<Option<Vec<_>>>()?;
    let restore = earlier
        .into_iter()
        .map(|(calendar, uid, ics, date)| {
            let left = now(&calendar, &uid);
            (calendar, ics, left, date)
        })
        .collect();
    calendar_change(delete, restore)
}

/// The recurrence id of a stored time, as occurrences report it.
fn wire_id(time: &EventTime) -> String {
    if time.is_date() {
        time.local.date().to_string()
    } else {
        time.to_utc().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
    }
}

/// The one event of a stored iCalendar text.
pub(super) fn read_before(ics: &str) -> Option<Event> {
    let mut parts = merge_parts(zephium_calendar::ical::parse_calendar(ics).ok()?);
    (parts.len() == 1).then(|| parts.pop()).flatten()
}

/// Writes one earlier state back. An event that is gone is made again.
async fn write_back(
    service: &zephium_calendar::service::CalendarService,
    calendar: &str,
    event: &Event,
    date: Option<&str>,
) -> Option<()> {
    let mut draft = draft_of_event(event).ok()?;
    if let Some(id) = date {
        service
            .update_occurrence(calendar, &event.uid, id, &draft)
            .await
            .ok()?;
        return Some(());
    }
    draft.rrule.clone_from(&event.rrule);
    let uid = if CalendarWriteTools::parts(service, calendar, &event.uid).is_empty() {
        service.create_event(calendar, &draft).await.ok()?.uid
    } else {
        service
            .update_event(calendar, &event.uid, &draft)
            .await
            .ok()?;
        event.uid.clone()
    };
    for item in &event.overrides {
        let id = wire_id(item.recurrence_id.as_ref()?);
        let draft = draft_of_event(item).ok()?;
        service
            .update_occurrence(calendar, &uid, &id, &draft)
            .await
            .ok()?;
    }
    for date in &event.exdates {
        service
            .delete_occurrence(calendar, &uid, &wire_id(date))
            .await
            .ok()?;
    }
    Some(())
}

/// Checks every revision before the first write, restores, then deletes. The
/// error is the closed word for the diagnostics line.
async fn put_back(
    app: &tauri::AppHandle,
    delete: &[CalendarCreated],
    restore: &[CalendarBefore],
) -> Result<(), &'static str> {
    if !crate::calendar::ask_enabled() {
        return Err("off");
    }
    let service = crate::calendar::ask_service(app).map_err(|_| "no_service")?;
    for (calendar, uid, left) in delete {
        let parts = CalendarWriteTools::parts(&service, calendar, uid);
        if parts.is_empty() || revision(&parts) != *left || has_guests(&parts) {
            return Err("changed");
        }
    }
    let mut earlier = Vec::new();
    for (calendar, ics, left, date) in restore {
        let event = read_before(ics).ok_or("record")?;
        let parts = CalendarWriteTools::parts(&service, calendar, &event.uid);
        if revision(&parts) != *left {
            return Err("changed");
        }
        earlier.push((calendar, event, date));
    }
    for (calendar, event, date) in earlier {
        write_back(&service, calendar, &event, date.as_deref())
            .await
            .ok_or("restore")?;
    }
    for (calendar, uid, _) in delete {
        service
            .delete_event(calendar, uid)
            .await
            .map_err(|_| "delete")?;
    }
    Ok(())
}

impl CalendarRestorer for crate::assist_v2::CalendarUndoHost {
    fn restore_calendar<'a>(
        &'a self,
        delete: &'a [CalendarCreated],
        restore: &'a [CalendarBefore],
    ) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let result = put_back(&self.0, delete, restore).await;
            let word = result.err().unwrap_or("ok");
            crate::write_diagnostic(format_args!("calendar: undo result={word}"));
            // A failed step may still have written something.
            crate::calendar::ask_changed(&self.0);
            result.is_ok()
        })
    }
}

// -- the calendar module -----------------------------------------------------

impl CalendarWriteTools {
    fn gate(&self) -> Result<(), ToolRefusal> {
        private_now()?;
        feature_gate(crate::calendar::ask_enabled())
    }

    fn service(&self) -> Result<Arc<zephium_calendar::service::CalendarService>, ToolRefusal> {
        crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)
    }

    /// The writable calendar named, or the first writable visible one.
    pub(super) fn calendar_for(
        service: &zephium_calendar::service::CalendarService,
        wanted: Option<&str>,
    ) -> Result<zephium_calendar::api::CalendarV1, ToolRefusal> {
        let calendars = service.calendars();
        let found = match wanted {
            Some(id) => calendars.into_iter().find(|calendar| calendar.id == id),
            None => calendars
                .into_iter()
                .find(|calendar| !calendar.read_only && calendar.visible),
        };
        match found {
            Some(calendar) if !calendar.read_only => Ok(calendar),
            Some(_) => Err(ToolRefusal::Invalid),
            None => Err(ToolRefusal::NotFound),
        }
    }

    /// The stored parts of `uid` in `calendar`.
    pub(super) fn parts(
        service: &zephium_calendar::service::CalendarService,
        calendar: &str,
        uid: &str,
    ) -> Vec<Event> {
        service
            .find_by_uid(uid)
            .into_iter()
            .filter(|item| item.calendar_id == calendar)
            .map(|item| item.event)
            .collect()
    }

    fn preview_of(
        &self,
        tool: &str,
        args: &Value,
        zone: &TimeZone,
    ) -> Result<ToolPreview, ToolRefusal> {
        let service = self.service()?;
        let mut preview = ToolPreview {
            items: items_of(tool),
            ..ToolPreview::default()
        };
        match tool {
            CREATE => {
                let create = parse_create(args, zone)?;
                let calendar = Self::calendar_for(&service, create.calendar.as_deref())?;
                preview.label = "Create a calendar event".to_owned();
                let repeats = match &create.repeat {
                    Some(rule) => Some((
                        repeat_words(rule),
                        first_dates(&create_draft(&create, zone.iana_name()))?,
                    )),
                    None => None,
                };
                preview.rows = vec![
                    ("Title".to_owned(), create.title),
                    ("When".to_owned(), when_text(&create.when)),
                    ("Calendar".to_owned(), one_line(&calendar.name, 100)),
                ];
                if let Some((words, dates)) = repeats {
                    preview.rows.push(("Repeats".to_owned(), words));
                    preview.rows.push(("First dates".to_owned(), dates));
                }
            }
            UPDATE => {
                let update = parse_update(args)?;
                let calendar = Self::calendar_for(&service, Some(&update.calendar))?;
                let moves = update.start.is_some() || update.end.is_some();
                let parts = Self::parts(&service, &calendar.id, &update.uid);
                let target = target_of(parts, update.asked, moves, zone)?;
                target_draft(&target, &update, zone)?;
                preview.label = "Change a calendar event".to_owned();
                preview.rows = vec![
                    ("Title".to_owned(), one_line(target.summary(), 100)),
                    ("Calendar".to_owned(), one_line(&calendar.name, 100)),
                    ("Changes".to_owned(), change_names(&update)),
                ];
                if let Some(dates) = dates_text(&target) {
                    preview.rows.push(("Dates".to_owned(), dates));
                }
                if let Target::All { master, .. } = &target {
                    if moves && !(master.exdates.is_empty() && master.overrides.is_empty()) {
                        preview.rows.push((
                            "Also".to_owned(),
                            "Earlier changes to single dates are dropped".to_owned(),
                        ));
                    }
                }
            }
            DELETE => {
                let (uid, id) = parse_delete(args)?;
                let calendar = Self::calendar_for(&service, Some(&id))?;
                let parts = Self::parts(&service, &calendar.id, &uid);
                let target = target_of(parts, parse_asked(args)?, false, zone)?;
                preview.label = "Delete a calendar event".to_owned();
                preview.rows = vec![
                    ("Event".to_owned(), one_line(target.summary(), 100)),
                    ("Calendar".to_owned(), one_line(&calendar.name, 100)),
                ];
                if let Some(dates) = dates_text(&target) {
                    preview.rows.push(("Dates".to_owned(), dates));
                }
            }
            RESPOND => {
                let respond = parse_respond(args)?;
                let (invitation, own) =
                    crate::calendar::ask_known_invitation(&respond.invitation_id)
                        .map_err(|_| ToolRefusal::NotFound)?;
                let described = service.describe_invitation(&invitation, &own);
                let target_cal = respond
                    .calendar
                    .as_deref()
                    .or(described.suggested_calendar.as_deref());
                let calendar = Self::calendar_for(&service, target_cal)?;
                let answer_label = match respond.response {
                    zephium_calendar::invite::Response::Accept => "Accept",
                    zephium_calendar::invite::Response::Tentative => "Tentative",
                    zephium_calendar::invite::Response::Decline => "Decline",
                };
                preview.label = "Answer a calendar invitation".to_owned();
                preview.rows = respond_rows(
                    &described.summary,
                    (&described.start, &described.end),
                    described.organizer.as_ref(),
                    answer_label,
                    &calendar.name,
                    zone,
                );
            }
            _ => return Err(ToolRefusal::Invalid),
        }
        Ok(preview)
    }
}

/// What a call changes, for the amount limit: one event or one invitation
/// answer. Every tool here changes something, so each counts one.
fn items_of(tool: &str) -> u32 {
    match tool {
        CREATE | UPDATE | DELETE | RESPOND => 1,
        _ => 0,
    }
}

/// The time of an invitation as the person reads it. The calendar module
/// writes a date, a wall clock time, or an instant ending in `Z`; an instant
/// is shown in `zone`. A text in no such form is shown as it comes.
pub(super) fn invitation_when(start: &str, end: &str, zone: &TimeZone) -> String {
    if let (Some(first), Some(after)) = (parse_day(start), parse_day(end)) {
        // The end of an all-day event is the day after its last one.
        return match after.yesterday() {
            Ok(last) if last > first => format!("{first} - {last}"),
            _ => first.to_string(),
        };
    }
    let local = |text: &str| {
        if text.ends_with('Z') {
            let at = text.parse::<Timestamp>().ok()?;
            Some(at.to_zoned(zone.clone()).datetime())
        } else {
            text.parse::<DateTime>().ok()
        }
    };
    match (local(start), local(end)) {
        (Some(start), Some(end)) => when_text(&When::Timed { start, end }),
        _ => format!("{start} - {end}"),
    }
}

/// The card of an invitation answer.
fn respond_rows(
    summary: &str,
    (start, end): (&str, &str),
    organizer: Option<&CalendarPersonV1>,
    answer: &str,
    calendar: &str,
    zone: &TimeZone,
) -> Vec<(String, String)> {
    let organizer = organizer.map_or_else(String::new, |person| match &person.name {
        Some(name) => format!("{name} <{}>", person.email),
        None => person.email.clone(),
    });
    vec![
        ("Event".to_owned(), one_line(summary, 100)),
        (
            "When".to_owned(),
            one_line(&invitation_when(start, end, zone), 100),
        ),
        ("Organizer".to_owned(), one_line(&organizer, 200)),
        ("Response".to_owned(), answer.to_owned()),
        ("Calendar".to_owned(), one_line(calendar, 100)),
    ]
}

impl AppTools for CalendarWriteTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            let zone = zephium_calendar::tz::viewer_zone();
            check(&request.name, &request.args, &zone)?;
            self.preview_of(&request.name, &request.args, &zone)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            let zone = zephium_calendar::tz::viewer_zone();
            check(&request.name, &request.args, &zone)?;
            let service = self.service()?;
            let mut undo = None;
            let content = match request.name.as_str() {
                CREATE => {
                    let create = parse_create(&request.args, &zone)?;
                    let calendar = Self::calendar_for(&service, create.calendar.as_deref())?;
                    let draft = create_draft(&create, zone.iana_name());
                    let created = service
                        .create_event(&calendar.id, &draft)
                        .await
                        .map_err(|error| write_failed(&service, "create", &calendar, error))?;
                    let left = revision(&Self::parts(&service, &created.calendar_id, &created.uid));
                    let named = json!([
                        created.calendar_id,
                        created.uid,
                        create.repeat.is_some(),
                        left
                    ]);
                    undo = undo_after(
                        &service,
                        vec![(created.calendar_id.clone(), created.uid.clone())],
                        Vec::new(),
                    );
                    format!("Event created.\n{CREATED_REF}{named}")
                }
                UPDATE => {
                    let update = parse_update(&request.args)?;
                    let calendar = Self::calendar_for(&service, Some(&update.calendar))?;
                    let moves = update.start.is_some() || update.end.is_some();
                    let parts = Self::parts(&service, &calendar.id, &update.uid);
                    let target = target_of(parts.clone(), update.asked, moves, &zone)?;
                    let draft = target_draft(&target, &update, &zone)?;
                    let earlier = match &target {
                        Target::One {
                            recurrence_id,
                            event,
                            ..
                        } => before_text(vec![event.clone()])
                            .map(|ics| (ics, Some(recurrence_id.clone()))),
                        _ => before_text(parts).map(|ics| (ics, None)),
                    };
                    match &target {
                        Target::One { recurrence_id, .. } => {
                            service
                                .update_occurrence(&calendar.id, &update.uid, recurrence_id, &draft)
                                .await
                        }
                        _ => {
                            service
                                .update_event(&calendar.id, &update.uid, &draft)
                                .await
                        }
                    }
                    .map_err(|error| write_failed(&service, "update", &calendar, error))?;
                    if let Some((ics, date)) = earlier {
                        undo = undo_after(
                            &service,
                            Vec::new(),
                            vec![(calendar.id.clone(), update.uid.clone(), ics, date)],
                        );
                    }
                    "Event changed.".to_owned()
                }
                DELETE => {
                    let (uid, id) = parse_delete(&request.args)?;
                    let calendar = Self::calendar_for(&service, Some(&id))?;
                    let parts = Self::parts(&service, &calendar.id, &uid);
                    let asked = parse_asked(&request.args)?;
                    let mut earlier = None;
                    match target_of(parts, asked, false, &zone)? {
                        Target::One {
                            recurrence_id,
                            event,
                            ..
                        } => {
                            // Microsoft has no way to bring a deleted date back.
                            let kept = account_kind(&service, &calendar)
                                != Some(CalendarAccountKindV1::Microsoft);
                            earlier = kept
                                .then(|| before_text(vec![event]))
                                .flatten()
                                .map(|ics| (ics, Some(recurrence_id.clone())));
                            service
                                .delete_occurrence(&calendar.id, &uid, &recurrence_id)
                                .await
                        }
                        _ => service.delete_event(&calendar.id, &uid).await,
                    }
                    .map_err(|error| write_failed(&service, "delete", &calendar, error))?;
                    if let Some((ics, date)) = earlier {
                        undo = undo_after(
                            &service,
                            Vec::new(),
                            vec![(calendar.id.clone(), uid.clone(), ics, date)],
                        );
                    }
                    "Event deleted.".to_owned()
                }
                RESPOND => {
                    let respond = parse_respond(&request.args)?;
                    let (invitation, own) =
                        crate::calendar::ask_known_invitation(&respond.invitation_id)
                            .map_err(|_| ToolRefusal::NotFound)?;
                    let target_cal = match respond.calendar {
                        Some(id) => Some(id),
                        None => {
                            service
                                .describe_invitation(&invitation, &own)
                                .suggested_calendar
                        }
                    };
                    let calendar = Self::calendar_for(&service, target_cal.as_deref())?;
                    let decline = crate::calendar::ask_decline_mode();
                    let reply = service
                        .respond_invitation(
                            &invitation,
                            &own,
                            respond.response,
                            Some(&calendar.id),
                            decline,
                        )
                        .await
                        .map_err(|error| write_failed(&service, "respond", &calendar, error))?;
                    if !reply.to.is_empty() {
                        crate::mail::ask_tools::ask_send_invitation_reply(
                            respond.account.as_deref(),
                            &reply.to,
                            &reply.subject,
                            &reply.body_text,
                            &reply.ics,
                        )
                        .await
                        .map_err(|_| ToolRefusal::Unavailable)?;
                    }
                    "Invitation answered and reply sent.".to_owned()
                }
                _ => return Err(ToolRefusal::Invalid),
            };
            crate::calendar::ask_changed(&self.app);
            Ok(ToolOutput { content, undo })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_calendar::model::{Alarm, EventStatus, PartStat, Person};

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    fn utc() -> TimeZone {
        TimeZone::UTC
    }

    fn create(extra: Value) -> Value {
        let mut args = json!({
            "title": "Dentist",
            "start": "2026-12-08T09:00",
            "end": "2026-12-08T10:00"
        });
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            args[key] = value;
        }
        args
    }

    fn event() -> Event {
        let start = EventTime {
            kind: TimeKind::Zoned(berlin()),
            local: "2026-12-08T09:00:00".parse().unwrap(),
        };
        let end = EventTime {
            kind: TimeKind::Zoned(berlin()),
            local: "2026-12-08T10:30:00".parse().unwrap(),
        };
        Event {
            uid: "uid-1".to_owned(),
            summary: "Dentist".to_owned(),
            description: "Bring card".to_owned(),
            location: "Main St".to_owned(),
            start,
            end,
            status: EventStatus::Confirmed,
            kind: Default::default(),
            organizer: None,
            attendees: Vec::new(),
            alarms: vec![Alarm {
                minutes_before: 15,
                from_end: false,
                action: "DISPLAY".to_owned(),
            }],
            url: None,
            sequence: 0,
            rrule: None,
            rdates: Vec::new(),
            exdates: Vec::new(),
            recurrence_id: None,
            overrides: Vec::new(),
        }
    }

    #[test]
    fn an_event_changed_since_has_another_revision() {
        let first = revision(&[event()]);
        assert_eq!(first, revision(&[event()]));
        let mut renamed = event();
        renamed.summary = "Doctor".to_owned();
        assert_ne!(first, revision(&[renamed]));
        assert_eq!(revision(&[]), "");
    }

    #[test]
    fn a_series_with_one_changed_date_is_kept_whole() {
        let mut changed = event();
        changed.summary = "Moved".to_owned();
        changed.recurrence_id = Some(changed.start.clone());
        let mut master = event();
        master.rrule = Some("FREQ=WEEKLY;BYDAY=TU".to_owned());
        master.overrides = vec![changed];
        let read = read_before(&before_text(vec![master]).unwrap()).unwrap();
        assert_eq!(read.overrides.len(), 1);
        assert_eq!(read.overrides[0].summary, "Moved");
        assert!(read.rrule.is_some());
        let mut guests = event();
        guests.attendees = vec![Person {
            email: "a@b.cc".to_owned(),
            name: None,
            partstat: PartStat::NeedsAction,
        }];
        assert_eq!(before_text(vec![guests]), None);
    }

    #[test]
    fn a_timed_event_needs_start_and_end_with_the_end_after_the_start() {
        assert!(parse_create(&create(json!({})), &utc()).is_ok());
        for (bad, refusal) in [
            (json!({"end": "2026-12-08T09:00"}), ToolRefusal::Invalid),
            (json!({"end": "2026-12-08T08:59"}), ToolRefusal::Invalid),
            (json!({"end": "2026-12-22T09:01"}), ToolRefusal::Invalid),
            // A day start with a timed end: the end must be a day too.
            (json!({"start": "2026-12-08"}), ToolRefusal::Argument("end")),
            (
                json!({"start": "2026-12-08 09:00"}),
                ToolRefusal::Argument("start"),
            ),
            (
                json!({"start": "2026-12-08T25:00"}),
                ToolRefusal::Argument("start"),
            ),
            (
                json!({"start": "2026-02-30T09:00"}),
                ToolRefusal::Argument("start"),
            ),
            (
                json!({"start": "2026-12-08T09:00:00"}),
                ToolRefusal::Argument("start"),
            ),
        ] {
            assert_eq!(
                parse_create(&create(bad.clone()), &utc()),
                Err(refusal),
                "{bad}"
            );
        }
        let mut no_end = create(json!({}));
        no_end.as_object_mut().unwrap().remove("end");
        assert_eq!(parse_create(&no_end, &utc()), Err(ToolRefusal::Invalid));
        // 14 days exactly is allowed, 15 is not.
        assert!(parse_create(&create(json!({"end": "2026-12-22T09:00"})), &utc()).is_ok());
        assert_eq!(
            parse_create(&create(json!({"end": "2026-12-23T09:00"})), &utc()),
            Err(ToolRefusal::Invalid),
            "15 days"
        );
    }

    #[test]
    fn a_time_the_zone_skips_is_refused() {
        // Europe/Berlin jumps from 02:00 to 03:00 on 2026-03-29.
        let gap = create(json!({"start": "2026-03-29T02:30", "end": "2026-03-29T04:00"}));
        assert_eq!(parse_create(&gap, &berlin()), Err(ToolRefusal::Invalid));
        assert!(parse_create(&gap, &utc()).is_ok(), "no gap in UTC");
        let fine = create(json!({"start": "2026-03-29T03:30", "end": "2026-03-29T04:00"}));
        assert!(parse_create(&fine, &berlin()).is_ok());
    }

    #[test]
    fn an_all_day_event_takes_a_date_and_nothing_timed() {
        let day = json!({"title": "Holiday", "date": "2026-12-24"});
        let parsed = parse_create(&day, &utc()).unwrap();
        assert_eq!(
            parsed.when,
            When::AllDay {
                first: day_of("2026-12-24"),
                last: day_of("2026-12-24"),
            }
        );
        let draft = create_draft(&parsed, Some("Europe/Berlin"));
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-24", "2026-12-25")
        );
        assert!(draft.all_day && draft.tzid.is_none());
        for (bad, refusal) in [
            (
                json!({"title": "x", "date": "2026-12-24", "start": "2026-12-24T09:00", "end": "2026-12-24T10:00"}),
                ToolRefusal::Invalid,
            ),
            (
                json!({"title": "x", "date": "2026-13-40"}),
                ToolRefusal::Argument("date"),
            ),
            (
                json!({"title": "x", "date": "24.12.2026"}),
                ToolRefusal::Argument("date"),
            ),
            (json!({"title": "x"}), ToolRefusal::Invalid),
        ] {
            assert_eq!(parse_create(&bad, &utc()), Err(refusal), "{bad}");
        }
    }

    fn day_of(text: &str) -> Date {
        text.parse().unwrap()
    }

    fn trip(start: &str, end: &str) -> Value {
        json!({"title": "Trip", "start": start, "end": end})
    }

    #[test]
    fn an_all_day_event_over_several_days_runs_from_first_to_last() {
        let parsed = parse_create(&trip("2027-06-01", "2027-06-03"), &utc()).unwrap();
        assert_eq!(
            parsed.when,
            When::AllDay {
                first: day_of("2027-06-01"),
                last: day_of("2027-06-03"),
            }
        );
        let draft = create_draft(&parsed, Some("Europe/Berlin"));
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-01", "2027-06-04"),
            "the end is the day after the last day"
        );
        assert!(draft.all_day && draft.tzid.is_none());
        assert_eq!(
            when_text(&parsed.when),
            "2027-06-01 to 2027-06-03 (all day)"
        );
    }

    #[test]
    fn one_day_is_the_same_as_before_as_a_date_or_as_equal_days() {
        for args in [
            json!({"title": "Holiday", "date": "2027-06-01"}),
            trip("2027-06-01", "2027-06-01"),
        ] {
            let parsed = parse_create(&args, &utc()).unwrap();
            assert_eq!(
                parsed.when,
                When::AllDay {
                    first: day_of("2027-06-01"),
                    last: day_of("2027-06-01"),
                },
                "{args}"
            );
            let draft = create_draft(&parsed, None);
            assert_eq!(
                (draft.start.as_str(), draft.end.as_str()),
                ("2027-06-01", "2027-06-02"),
                "{args}"
            );
            assert_eq!(when_text(&parsed.when), "2027-06-01 (all day)");
        }
    }

    #[test]
    fn a_several_day_event_can_cross_a_month_or_a_year() {
        let month = create_draft(
            &parse_create(&trip("2027-05-31", "2027-06-02"), &utc()).unwrap(),
            None,
        );
        assert_eq!(
            (month.start.as_str(), month.end.as_str()),
            ("2027-05-31", "2027-06-03")
        );
        let year = create_draft(
            &parse_create(&trip("2026-12-30", "2027-01-02"), &utc()).unwrap(),
            None,
        );
        assert_eq!(
            (year.start.as_str(), year.end.as_str()),
            ("2026-12-30", "2027-01-03")
        );
    }

    #[test]
    fn a_day_mixed_with_a_time_is_refused() {
        for (bad, refusal) in [
            (
                trip("2027-06-01", "2027-06-03T10:00"),
                ToolRefusal::Argument("end"),
            ),
            (
                trip("2027-06-01T09:00", "2027-06-03"),
                ToolRefusal::Argument("end"),
            ),
            (
                json!({"title": "x", "date": "2027-06-01", "end": "2027-06-03"}),
                ToolRefusal::Invalid,
            ),
            (
                json!({"title": "x", "date": "2027-06-01", "start": "2027-06-01"}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(parse_create(&bad, &utc()), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn a_reversed_or_too_long_all_day_event_is_refused() {
        assert_eq!(
            parse_create(&trip("2027-06-03", "2027-06-01"), &utc()),
            Err(ToolRefusal::Invalid),
            "reversed"
        );
        // Both ends count, so 60 days (1 June to 30 July) is the most.
        let sixty = parse_create(&trip("2027-06-01", "2027-07-30"), &utc()).unwrap();
        assert_eq!(
            create_draft(&sixty, None).end,
            "2027-07-31",
            "60 days is allowed"
        );
        assert_eq!(
            parse_create(&trip("2027-06-01", "2027-07-31"), &utc()),
            Err(ToolRefusal::Invalid),
            "61 days"
        );
        assert_eq!(
            parse_create(&trip("2027-06-01", "2027-02-30"), &utc()),
            Err(ToolRefusal::Argument("end")),
            "not a day"
        );
    }

    #[test]
    fn a_several_day_event_can_repeat_from_its_first_day() {
        let repeated = parse_create(
            &json!({"title": "Trip", "start": "2027-06-01", "end": "2027-06-03", "repeat": {"every": "week"}}),
            &utc(),
        )
        .unwrap();
        let draft = create_draft(&repeated, None);
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-01", "2027-06-04")
        );
        assert_eq!(draft.recurrence, repeated.repeat);
        // 1 June 2027 is a Tuesday.
        assert_eq!(draft.recurrence.unwrap().by_day, ["TU"]);
    }

    #[test]
    fn no_guests_and_no_raw_rule_can_be_asked_for() {
        for key in [
            "attendees",
            "guests",
            "rrule",
            "recurrence",
            "invite",
            "organizer",
            "url",
        ] {
            assert_eq!(
                parse_create(&create(json!({ key: ["a@b.cc"] })), &utc()),
                Err(ToolRefusal::Invalid),
                "{key}"
            );
        }
        for key in ["attendees", "rrule", "all_day"] {
            assert_eq!(
                parse_update(&json!({"uid": "u", "calendar": "c", "title": "x", key: 1})),
                Err(ToolRefusal::Invalid),
                "{key}"
            );
        }
    }

    #[test]
    fn a_repeating_event_carries_the_rule_into_its_draft() {
        let parsed = parse_create(&create(json!({"repeat": {"every": "week"}})), &utc()).unwrap();
        let draft = create_draft(&parsed, Some("Europe/Berlin"));
        assert_eq!(draft.recurrence, parsed.repeat);
        assert_eq!(draft.recurrence.unwrap().by_day, ["TU"]);
        assert_eq!(
            parse_create(&create(json!({"repeat": {"every": "hour"}})), &utc()),
            Err(ToolRefusal::Argument("repeat.every"))
        );
    }

    #[test]
    fn reminders_are_one_of_the_allowed_minutes() {
        for minutes in REMINDERS {
            let args = create(json!({"reminder_minutes": minutes}));
            assert_eq!(parse_create(&args, &utc()).unwrap().reminder, Some(minutes));
            assert_eq!(
                create_draft(&parse_create(&args, &utc()).unwrap(), None).reminders,
                vec![minutes]
            );
        }
        for bad in [
            json!(1),
            json!(7),
            json!(61),
            json!(120),
            json!(-5),
            json!("10"),
            json!(2.5),
        ] {
            assert_eq!(
                parse_create(&create(json!({"reminder_minutes": bad.clone()})), &utc()),
                Err(ToolRefusal::Argument("reminder_minutes")),
                "{bad}"
            );
        }
        assert_eq!(
            parse_create(&create(json!({})), &utc()).unwrap().reminder,
            None
        );
    }

    #[test]
    fn text_fields_are_bounded() {
        assert!(parse_create(&create(json!({"title": "t".repeat(200)})), &utc()).is_ok());
        for (bad, name) in [
            (json!({"title": "t".repeat(201)}), "title"),
            (json!({"title": ""}), "title"),
            (json!({"location": "l".repeat(201)}), "location"),
            (json!({"notes": "n".repeat(2_001)}), "notes"),
            (json!({"calendar": "c".repeat(65)}), "calendar"),
            (json!({"calendar": "c\nd"}), "calendar"),
        ] {
            assert_eq!(
                parse_create(&create(bad.clone()), &utc()),
                Err(ToolRefusal::Argument(name)),
                "{bad}"
            );
        }
        let parsed = parse_create(
            &create(json!({"title": "a\nb", "location": "x\ny"})),
            &utc(),
        )
        .unwrap();
        assert_eq!(
            (parsed.title.as_str(), parsed.location.as_str()),
            ("a b", "x y")
        );
    }

    #[test]
    fn a_new_event_is_written_as_wall_clock_in_the_viewers_zone() {
        let parsed = parse_create(&create(json!({"notes": "n", "location": "L"})), &utc()).unwrap();
        let draft = create_draft(&parsed, Some("Europe/Berlin"));
        assert_eq!(draft.start, "2026-12-08T09:00:00");
        assert_eq!(draft.end, "2026-12-08T10:00:00");
        assert_eq!(draft.tzid.as_deref(), Some("Europe/Berlin"));
        assert!(!draft.all_day && draft.rrule.is_none() && draft.recurrence.is_none());
        assert_eq!(
            (draft.description.as_str(), draft.location.as_str()),
            ("n", "L")
        );
        assert!(
            create_draft(&parsed, None).tzid.is_none(),
            "floating when the zone has no name"
        );
    }

    #[test]
    fn an_update_needs_a_target_and_one_change() {
        let base = json!({"uid": "uid-1", "calendar": "cal-1"});
        assert_eq!(parse_update(&base), Err(ToolRefusal::Invalid));
        let mut with = base.clone();
        with["title"] = json!("New");
        assert!(parse_update(&with).is_ok());
        for (bad, refusal) in [
            (
                json!({"calendar": "cal-1", "title": "x"}),
                ToolRefusal::Argument("uid"),
            ),
            (
                json!({"uid": "uid-1", "title": "x"}),
                ToolRefusal::Argument("calendar"),
            ),
            (
                json!({"uid": "u".repeat(256), "calendar": "c", "title": "x"}),
                ToolRefusal::Argument("uid"),
            ),
            (
                json!({"uid": "u\nv", "calendar": "c", "title": "x"}),
                ToolRefusal::Argument("uid"),
            ),
            (
                json!({"uid": "u", "calendar": "c", "start": "tomorrow"}),
                ToolRefusal::Argument("start"),
            ),
        ] {
            assert_eq!(parse_update(&bad), Err(refusal), "{bad}");
        }
        assert_eq!(
            parse_delete(&base),
            Ok(("uid-1".to_owned(), "cal-1".to_owned()))
        );
        assert_eq!(
            parse_delete(&json!({"uid": "u", "calendar": "c", "title": "x"})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_uid_up_to_max_uid_characters_is_accepted_and_one_more_is_refused() {
        let target = |uid: String| parse_delete(&json!({"uid": uid, "calendar": "cal-1"}));
        assert!(target("u".repeat(140)).is_ok());
        assert!(target("u".repeat(MAX_UID)).is_ok());
        assert_eq!(
            target("u".repeat(MAX_UID + 1)),
            Err(ToolRefusal::Argument("uid"))
        );
    }

    #[test]
    fn repeating_and_guest_events_are_not_edited_or_deleted() {
        assert!(plain_event(&event()).is_ok());
        let mut repeating = event();
        repeating.rrule = Some("FREQ=WEEKLY".to_owned());
        assert_eq!(plain_event(&repeating), Err(ToolRefusal::Invalid));
        let mut with_dates = event();
        with_dates.rdates = vec![event().start];
        assert_eq!(plain_event(&with_dates), Err(ToolRefusal::Invalid));
        let mut guests = event();
        guests.attendees = vec![Person {
            email: "a@b.cc".to_owned(),
            name: None,
            partstat: PartStat::NeedsAction,
        }];
        assert_eq!(plain_event(&guests), Err(ToolRefusal::Invalid));
        let mut instance = event();
        instance.recurrence_id = Some(event().start);
        assert_eq!(plain_event(&instance), Err(ToolRefusal::Invalid));
        let update = parse_update(&json!({"uid": "uid-1", "calendar": "c", "title": "x"})).unwrap();
        assert_eq!(
            updated_draft(&repeating, &update, &utc()).err(),
            Some(ToolRefusal::Invalid)
        );
        assert_eq!(
            updated_draft(&guests, &update, &utc()).err(),
            Some(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_repeating_event_needs_a_scope_and_one_needs_its_date() {
        let mut series = event();
        series.rrule = Some("FREQ=WEEKLY;BYDAY=TU".to_owned());
        let asked = |args: Value| parse_asked(&args).unwrap();
        let of = |args: Value| target_of(vec![series.clone()], asked(args), false, &berlin());
        assert_eq!(of(json!({})).err(), Some(ToolRefusal::Argument("scope")));
        assert_eq!(
            of(json!({"scope": "one"})).err(),
            Some(ToolRefusal::Argument("date"))
        );
        assert!(matches!(
            of(json!({"scope": "one", "date": "2026-12-15"})),
            Ok(Target::One { .. })
        ));
        assert!(matches!(
            of(json!({"scope": "all"})),
            Ok(Target::All { .. })
        ));
        assert_eq!(
            parse_asked(&json!({"scope": "later"})),
            Err(ToolRefusal::Argument("scope"))
        );
        assert_eq!(
            target_of(
                vec![event()],
                asked(json!({"scope": "one"})),
                false,
                &berlin()
            )
            .err(),
            Some(ToolRefusal::Argument("scope"))
        );
    }

    #[test]
    fn moving_the_series_keeps_the_rule_and_the_first_date() {
        let mut series = event();
        series.rrule = Some("FREQ=WEEKLY;BYDAY=TU".to_owned());
        let update = parse_update(&json!({"uid": "u", "calendar": "c", "scope": "all", "date": "2026-12-15", "start": "2026-12-16T14:00"})).unwrap();
        let target = target_of(vec![series], update.asked, true, &berlin()).unwrap();
        let draft = target_draft(&target, &update, &berlin()).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-09T14:00:00", "2026-12-09T15:30:00")
        );
        assert_eq!(draft.rrule.as_deref(), Some("FREQ=WEEKLY;BYDAY=WE"));
    }

    #[test]
    fn an_update_keeps_everything_it_was_not_asked_to_change() {
        let update =
            parse_update(&json!({"uid": "uid-1", "calendar": "c", "title": "Checkup"})).unwrap();
        let draft = updated_draft(&event(), &update, &utc()).unwrap();
        assert_eq!(draft.summary, "Checkup");
        assert_eq!(draft.description, "Bring card");
        assert_eq!(draft.location, "Main St");
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-08T09:00:00", "2026-12-08T10:30:00")
        );
        assert_eq!(draft.tzid.as_deref(), Some("Europe/Berlin"));
        assert_eq!(draft.reminders, vec![15]);
        assert!(draft.rrule.is_none() && draft.recurrence.is_none());
    }

    #[test]
    fn a_new_start_keeps_the_length_and_a_new_end_is_checked() {
        let moved =
            parse_update(&json!({"uid": "u", "calendar": "c", "start": "2026-12-09T14:00"}))
                .unwrap();
        let draft = updated_draft(&event(), &moved, &utc()).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-09T14:00:00", "2026-12-09T15:30:00")
        );
        let end_only =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2026-12-08T11:00"})).unwrap();
        assert_eq!(
            updated_draft(&event(), &end_only, &utc()).unwrap().end,
            "2026-12-08T11:00:00"
        );
        let before =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2026-12-08T08:00"})).unwrap();
        assert_eq!(
            updated_draft(&event(), &before, &utc()).err(),
            Some(ToolRefusal::Invalid)
        );
        let too_long =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2026-12-30T08:00"})).unwrap();
        assert_eq!(
            updated_draft(&event(), &too_long, &utc()).err(),
            Some(ToolRefusal::Invalid)
        );
        let gap = parse_update(&json!({"uid": "u", "calendar": "c", "start": "2027-03-28T02:30"}))
            .unwrap();
        assert_eq!(
            updated_draft(&event(), &gap, &utc()).err(),
            Some(ToolRefusal::Invalid),
            "Berlin skips 02:30"
        );
    }

    #[test]
    fn an_all_day_event_keeps_its_days() {
        let mut all_day = event();
        all_day.start = EventTime::date("2026-12-24".parse().unwrap());
        all_day.end = EventTime::date("2026-12-25".parse().unwrap());
        let times =
            parse_update(&json!({"uid": "u", "calendar": "c", "start": "2026-12-24T09:00"}))
                .unwrap();
        assert_eq!(
            updated_draft(&all_day, &times, &utc()).err(),
            Some(ToolRefusal::Invalid)
        );
        let title = parse_update(&json!({"uid": "u", "calendar": "c", "title": "X-mas"})).unwrap();
        let draft = updated_draft(&all_day, &title, &utc()).unwrap();
        assert!(draft.all_day);
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-24", "2026-12-25")
        );
    }

    fn all_day_event(first: &str, after: &str) -> Event {
        let mut ev = event();
        ev.start = EventTime::date(day_of(first));
        ev.end = EventTime::date(day_of(after));
        ev
    }

    #[test]
    fn an_all_day_event_can_be_moved_lengthened_and_shortened() {
        let three_days = all_day_event("2027-06-01", "2027-06-04");
        // Only start: the 3-day length stays.
        let moved =
            parse_update(&json!({"uid": "u", "calendar": "c", "start": "2027-06-10"})).unwrap();
        let draft = updated_draft(&three_days, &moved, &utc()).unwrap();
        assert!(draft.all_day && draft.tzid.is_none());
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-10", "2027-06-13")
        );
        // Only end: the first day stays (lengthen).
        let longer =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2027-06-05"})).unwrap();
        let draft = updated_draft(&three_days, &longer, &utc()).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-01", "2027-06-06")
        );
        // Only end: shorten to 2 days, or to 1 day.
        let shorter =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2027-06-02"})).unwrap();
        assert_eq!(
            updated_draft(&three_days, &shorter, &utc()).unwrap().end,
            "2027-06-03"
        );
        let one_day =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2027-06-01"})).unwrap();
        let draft = updated_draft(&three_days, &one_day, &utc()).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-01", "2027-06-02")
        );
        // Both start and end.
        let both = parse_update(
            &json!({"uid": "u", "calendar": "c", "start": "2027-06-10", "end": "2027-06-11"}),
        )
        .unwrap();
        let draft = updated_draft(&three_days, &both, &utc()).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-10", "2027-06-12")
        );
        // 60 days is the most; 61 or reversed is refused.
        let sixty =
            parse_update(&json!({"uid": "u", "calendar": "c", "end": "2027-07-30"})).unwrap();
        assert_eq!(
            updated_draft(&three_days, &sixty, &utc()).unwrap().end,
            "2027-07-31"
        );
        for bad in [
            json!({"uid": "u", "calendar": "c", "end": "2027-07-31"}),
            json!({"uid": "u", "calendar": "c", "end": "2027-05-31"}),
            json!({"uid": "u", "calendar": "c", "start": "2027-06-05", "end": "2027-06-04"}),
        ] {
            let update = parse_update(&bad).unwrap();
            assert_eq!(
                updated_draft(&three_days, &update, &utc()).err(),
                Some(ToolRefusal::Invalid),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_all_day_series_moves_one_date_or_the_whole_series() {
        let mut series = all_day_event("2026-12-08", "2026-12-10");
        series.rrule = Some("FREQ=WEEKLY;BYDAY=TU".to_owned());
        // One date of the series.
        let one = parse_update(&json!({
            "uid": "u", "calendar": "c", "scope": "one", "date": "2026-12-15",
            "start": "2026-12-16", "end": "2026-12-18"
        }))
        .unwrap();
        let target = target_of(vec![series.clone()], one.asked, true, &berlin()).unwrap();
        assert!(matches!(
            &target,
            Target::One { recurrence_id, .. } if recurrence_id == "2026-12-15"
        ));
        let draft = target_draft(&target, &one, &berlin()).unwrap();
        assert!(draft.all_day && draft.tzid.is_none());
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-16", "2026-12-19")
        );
        // Whole series: move and lengthen.
        let all = parse_update(&json!({
            "uid": "u", "calendar": "c", "scope": "all", "date": "2026-12-15",
            "start": "2026-12-16", "end": "2026-12-18"
        }))
        .unwrap();
        let target = target_of(vec![series.clone()], all.asked, true, &berlin()).unwrap();
        let draft = target_draft(&target, &all, &berlin()).unwrap();
        assert!(draft.all_day && draft.tzid.is_none());
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-09", "2026-12-12")
        );
        assert_eq!(draft.rrule.as_deref(), Some("FREQ=WEEKLY;BYDAY=WE"));
        // Whole series: lengthen only keeps the first day and rule.
        let longer = parse_update(&json!({
            "uid": "u", "calendar": "c", "scope": "all", "date": "2026-12-15",
            "end": "2026-12-18"
        }))
        .unwrap();
        let target = target_of(vec![series.clone()], longer.asked, true, &berlin()).unwrap();
        let draft = target_draft(&target, &longer, &berlin()).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-08", "2026-12-12")
        );
        assert_eq!(draft.rrule.as_deref(), Some("FREQ=WEEKLY;BYDAY=TU"));
        // Whole series move without date is refused.
        let no_date = parse_update(&json!({
            "uid": "u", "calendar": "c", "scope": "all", "start": "2026-12-16"
        }))
        .unwrap();
        assert_eq!(
            target_of(vec![series], no_date.asked, true, &berlin()).err(),
            Some(ToolRefusal::Argument("date"))
        );
    }

    #[test]
    fn days_and_times_cannot_be_mixed_in_an_update() {
        for mixed in [
            json!({"uid": "u", "calendar": "c", "start": "2027-06-01", "end": "2027-06-03T10:00"}),
            json!({"uid": "u", "calendar": "c", "start": "2027-06-01T09:00", "end": "2027-06-03"}),
        ] {
            assert_eq!(parse_update(&mixed), Err(ToolRefusal::Invalid), "{mixed}");
        }
        // Days for a timed event are refused.
        for day_change in [
            json!({"uid": "u", "calendar": "c", "start": "2026-12-09"}),
            json!({"uid": "u", "calendar": "c", "end": "2026-12-09"}),
        ] {
            let update = parse_update(&day_change).unwrap();
            assert_eq!(
                updated_draft(&event(), &update, &utc()).err(),
                Some(ToolRefusal::Invalid),
                "{day_change}"
            );
        }
        // Times for an all-day event are refused.
        let all_day = all_day_event("2027-06-01", "2027-06-02");
        for time_change in [
            json!({"uid": "u", "calendar": "c", "start": "2027-06-01T09:00"}),
            json!({"uid": "u", "calendar": "c", "end": "2027-06-01T10:00"}),
        ] {
            let update = parse_update(&time_change).unwrap();
            assert_eq!(
                updated_draft(&all_day, &update, &utc()).err(),
                Some(ToolRefusal::Invalid),
                "{time_change}"
            );
        }
        // date without scope stays refused for a non-repeating event.
        let with_date = parse_update(
            &json!({"uid": "u", "calendar": "c", "date": "2027-06-01", "start": "2027-06-02"}),
        )
        .unwrap();
        assert_eq!(
            target_of(vec![all_day], with_date.asked, true, &utc()).err(),
            Some(ToolRefusal::Argument("date"))
        );
    }

    #[test]
    fn utc_and_floating_events_are_written_back_in_their_own_form() {
        let mut stored_utc = event();
        stored_utc.start = EventTime::utc("2026-12-08T08:00:00Z".parse().unwrap());
        stored_utc.end = EventTime::utc("2026-12-08T09:00:00Z".parse().unwrap());
        let draft = draft_of_event(&stored_utc).unwrap();
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2026-12-08T08:00:00Z", "2026-12-08T09:00:00Z")
        );
        assert!(draft.tzid.is_none());
        let berlin_text =
            parse_update(&json!({"uid": "u", "calendar": "c", "start": "2026-12-09T10:00"}))
                .unwrap();
        let moved = updated_draft(&stored_utc, &berlin_text, &berlin()).unwrap();
        assert_eq!(
            moved.start, "2026-12-09T09:00:00Z",
            "10:00 in Berlin is 09:00 UTC"
        );
        let mut floating = event();
        floating.start.kind = TimeKind::Floating;
        floating.end.kind = TimeKind::Floating;
        let draft = draft_of_event(&floating).unwrap();
        assert!(draft.tzid.is_none() && draft.start == "2026-12-08T09:00:00");
    }

    #[test]
    fn every_failure_has_its_own_closed_word() {
        use CalendarError as E;
        let all = [
            E::InvalidInput,
            E::TooLarge,
            E::Limit,
            E::Parse,
            E::Network,
            E::Timeout,
            E::Insecure,
            E::Unauthorized,
            E::Forbidden,
            E::NotFound,
            E::Conflict,
            E::Server,
            E::Unsupported,
            E::ReadOnly,
            E::Storage,
            E::Credentials,
        ];
        let words: std::collections::HashSet<_> = all.into_iter().map(cause_word).collect();
        assert_eq!(words.len(), all.len());
        assert!(words
            .iter()
            .all(|word| word.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')));
        assert_eq!(
            failed_line(
                "create",
                Some(CalendarAccountKindV1::Google),
                E::Unauthorized
            ),
            "calendar: ask_write_failed op=create kind=google cause=unauthorized"
        );
        assert_eq!(kind_word(None), "local");
    }

    #[test]
    fn changes_are_named_without_their_content() {
        let update = parse_update(&json!({"uid": "u", "calendar": "c", "title": "secret", "notes": "secret", "start": "2026-12-09T09:00"})).unwrap();
        assert_eq!(change_names(&update), "title, start, notes");
    }

    #[test]
    fn check_refuses_unknown_tools_and_includes_respond_tool() {
        assert_eq!(
            check("calendar_create_series", &json!({}), &utc()),
            Err(ToolRefusal::Invalid)
        );
        assert!(check(CREATE, &create(json!({})), &utc()).is_ok());
        assert!(tool_specs()
            .iter()
            .any(|tool| tool.def.name == "calendar_respond"));
    }

    #[test]
    fn create_and_update_are_changes_and_delete_is_destructive() {
        let organizer = CalendarPersonV1 {
            email: "o@x.org".to_owned(),
            name: Some("Ann".to_owned()),
            partstat: "accepted".to_owned(),
        };
        let rows = respond_rows(
            "Plan",
            ("2026-12-08T08:00:00Z", "2026-12-08T09:00:00Z"),
            Some(&organizer),
            "Accept",
            "Work",
            &berlin(),
        );
        assert_eq!(
            rows[1],
            (
                "When".to_owned(),
                "2026-12-08 09:00 - 2026-12-08 10:00".to_owned()
            )
        );
        assert_eq!(
            rows[2],
            ("Organizer".to_owned(), "Ann <o@x.org>".to_owned())
        );
        let seen: Vec<_> = tool_specs()
            .iter()
            .map(|tool| {
                (
                    tool.def.name.clone(),
                    tool.source,
                    tool.risk,
                    tool.def.schema["additionalProperties"].clone(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (
                    CREATE.to_owned(),
                    Source::Calendar,
                    Risk::Change,
                    json!(false)
                ),
                (
                    UPDATE.to_owned(),
                    Source::Calendar,
                    Risk::Change,
                    json!(false)
                ),
                (
                    DELETE.to_owned(),
                    Source::Calendar,
                    Risk::Destructive,
                    json!(false)
                ),
                (
                    RESPOND.to_owned(),
                    Source::Calendar,
                    Risk::Outward,
                    json!(false)
                ),
            ]
        );
    }

    #[test]
    fn every_change_counts_one_and_no_look_counts() {
        for spec in tool_specs() {
            let expected = u32::from(!spec.risk.is_look());
            assert_eq!(items_of(&spec.def.name), expected, "{}", spec.def.name);
        }
    }

    #[test]
    fn an_invitation_time_is_local_and_all_day_is_dates() {
        let when = |start, end| invitation_when(start, end, &berlin());
        assert_eq!(
            when("2026-07-01T22:30:00Z", "2026-07-01T23:00:00Z"),
            "2026-07-02 00:30 - 2026-07-02 01:00"
        );
        assert_eq!(
            when("2026-12-08T08:00:00", "2026-12-08T09:00:00"),
            "2026-12-08 08:00 - 2026-12-08 09:00"
        );
        assert_eq!(when("2026-12-24", "2026-12-25"), "2026-12-24");
        assert_eq!(when("2026-12-24", "2026-12-27"), "2026-12-24 - 2026-12-26");
    }

    #[test]
    fn respond_argument_validation() {
        let ok = parse_respond(&json!({
            "invitation_id": "inv-123",
            "response": "accept",
            "calendar": "cal-1",
            "account": "acc-1"
        }))
        .unwrap();
        assert_eq!(ok.invitation_id, "inv-123");
        assert_eq!(ok.response, zephium_calendar::invite::Response::Accept);

        assert_eq!(
            parse_respond(&json!({"invitation_id": "", "response": "accept"})),
            Err(ToolRefusal::Argument("invitation_id"))
        );
        assert_eq!(
            parse_respond(&json!({"invitation_id": "inv-1", "response": "maybe"})),
            Err(ToolRefusal::Argument("response"))
        );
        assert_eq!(
            parse_respond(&json!({"invitation_id": "inv\n1", "response": "decline"})),
            Err(ToolRefusal::Argument("invitation_id"))
        );
        assert_eq!(
            parse_respond(&json!({"invitation_id": "inv-1", "response": "tentative", "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn an_invitation_id_from_mail_is_accepted_and_an_unknown_one_is_not_found() {
        // The shape of the ids `calendar::remember_invitation` hands out: `inv-`,
        // 32 hex digits, `-` and a counter.
        let id = format!("inv-{}-7", "0a".repeat(16));
        assert!(parse_respond(&json!({"invitation_id": id, "response": "accept"})).is_ok());
        // The lookup the card and the run both use: an id no invitation has.
        assert!(matches!(
            crate::calendar::ask_known_invitation(&format!("inv-{}-0", "f".repeat(32))),
            Err(CalendarError::NotFound)
        ));
        assert!(tool_specs().iter().any(|tool| {
            tool.def.name == RESPOND
                && tool.def.description.contains("mail_look")
                && tool.def.description.contains("invitation")
        }));
    }

    #[test]
    fn the_answer_card_shows_meeting_time_organizer_and_answer() {
        let organizer = CalendarPersonV1 {
            email: "o@x.org".to_owned(),
            name: None,
            partstat: "accepted".to_owned(),
        };
        let rows = respond_rows(
            "Plan",
            ("2026-12-08T08:00:00Z", "2026-12-08T09:00:00Z"),
            Some(&organizer),
            "Decline",
            "Work",
            &berlin(),
        );
        let row = |label: &str| {
            rows.iter()
                .find(|(name, _)| name == label)
                .map(|(_, text)| text.as_str())
        };
        assert_eq!(row("Event"), Some("Plan"));
        assert_eq!(row("When"), Some("2026-12-08 09:00 - 2026-12-08 10:00"));
        assert_eq!(row("Organizer"), Some("o@x.org"));
        assert_eq!(row("Response"), Some("Decline"));
        assert_eq!(row("Calendar"), Some("Work"));
    }
}
