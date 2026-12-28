//! Repeating events (`docs/fork-ai-tools.md`). No tool of its own yet: every
//! name is refused. The repeat rule of `calendar_create` is read here: it offers
//! no more than the window for events does. So are the date and the series that
//! `calendar_update` and `calendar_delete` work on; the app has no "this and
//! later", so neither does the AI.

use serde_json::{json, Value};
use zephium_calendar::api::{
    apply_draft, occurrence_wire, CalendarEventDraftV1, CalendarRecurrenceV1,
};
use zephium_calendar::jiff::civil::{Date, DateTime};
use zephium_calendar::jiff::tz::TimeZone;
use zephium_calendar::jiff::{SignedDuration, Span, Timestamp};
use zephium_calendar::model::{Event, EventTime, TimeKind};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

pub(super) const ROWS: &[Row] = &[];

/// The most an interval or a count may be, as in the window.
const MAX_EVERY: u64 = 1_000;
const WEEKDAYS: [(&str, &str); 7] = [
    ("MO", "Monday"),
    ("TU", "Tuesday"),
    ("WE", "Wednesday"),
    ("TH", "Thursday"),
    ("FR", "Friday"),
    ("SA", "Saturday"),
    ("SU", "Sunday"),
];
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

/// The schema of the `repeat` argument.
pub(super) fn repeat_schema() -> Value {
    json!({
        "type": "object",
        "description": "Makes the event repeat. Monthly and yearly use the day of the start. Give count or until, or neither for no end.",
        "properties": {
            "every": {"type": "string", "enum": ["day", "week", "month", "year"]},
            "interval": {"type": "integer", "minimum": 1, "maximum": MAX_EVERY},
            "weekdays": {"type": "array", "maxItems": 7, "items": {"type": "string", "enum": ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]}, "description": "Only with week"},
            "until": {"type": "string", "maxLength": 10, "description": "Last day, YYYY-MM-DD"},
            "count": {"type": "integer", "minimum": 1, "maximum": MAX_EVERY}
        },
        "required": ["every"],
        "additionalProperties": false
    })
}

fn weekday_code(date: Date) -> &'static str {
    let index = usize::try_from(date.weekday().to_monday_zero_offset()).unwrap_or(0);
    WEEKDAYS[index % 7].0
}

fn given<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|found| !found.is_null())
}

fn number(value: &Value, key: &str, name: &'static str) -> Result<Option<u32>, ToolRefusal> {
    given(value, key)
        .map(|found| {
            found
                .as_u64()
                .filter(|n| (1..=MAX_EVERY).contains(n))
                .and_then(|n| u32::try_from(n).ok())
                .ok_or(ToolRefusal::Argument(name))
        })
        .transpose()
}

/// The rule of `repeat` for an event starting on `start`, in the form the
/// window writes it. A refusal names the part that is wrong.
pub(super) fn parse_repeat(
    value: &Value,
    start: Date,
) -> Result<CalendarRecurrenceV1, ToolRefusal> {
    if !value.is_object() || !only_keys(value, &["every", "interval", "weekdays", "until", "count"])
    {
        return Err(ToolRefusal::Argument("repeat"));
    }
    let freq = match value.get("every").and_then(Value::as_str) {
        Some("day") => "daily",
        Some("week") => "weekly",
        Some("month") => "monthly",
        Some("year") => "yearly",
        _ => return Err(ToolRefusal::Argument("repeat.every")),
    };
    let mut rule = CalendarRecurrenceV1 {
        freq: freq.to_owned(),
        interval: number(value, "interval", "repeat.interval")?.unwrap_or(1),
        count: number(value, "count", "repeat.count")?,
        until: None,
        by_day: Vec::new(),
        by_month_day: Vec::new(),
        by_month: Vec::new(),
        custom: false,
    };
    if let Some(until) = given(value, "until") {
        let date = until
            .as_str()
            .filter(|text| text.len() == 10)
            .and_then(|text| text.parse::<Date>().ok())
            .filter(|date| *date >= start && rule.count.is_none())
            .ok_or(ToolRefusal::Argument("repeat.until"))?;
        rule.until = Some(date.to_string());
    }
    let weekdays = match given(value, "weekdays") {
        None => Vec::new(),
        Some(list) => {
            let refused = ToolRefusal::Argument("repeat.weekdays");
            let list = list.as_array().ok_or(refused)?;
            let days: Vec<&str> = WEEKDAYS
                .iter()
                .map(|(code, _)| *code)
                .filter(|code| list.iter().any(|day| day.as_str() == Some(*code)))
                .collect();
            // Unknown and doubled names leave the two lengths apart.
            if freq != "weekly" || days.is_empty() || days.len() != list.len() {
                return Err(refused);
            }
            days
        }
    };
    let day = i32::from(start.day());
    match freq {
        "weekly" if weekdays.is_empty() => rule.by_day = vec![weekday_code(start).to_owned()],
        "weekly" => rule.by_day = weekdays.into_iter().map(str::to_owned).collect(),
        "monthly" => rule.by_month_day = vec![day],
        "yearly" => {
            rule.by_month = vec![u32::from(start.month().unsigned_abs())];
            rule.by_month_day = vec![day];
        }
        _ => {}
    }
    Ok(rule)
}

/// The rule in words, for the card.
pub(super) fn repeat_words(rule: &CalendarRecurrenceV1) -> String {
    let unit = match rule.freq.as_str() {
        "daily" => "day",
        "weekly" => "week",
        "monthly" => "month",
        _ => "year",
    };
    let mut words = if rule.interval == 1 {
        format!("Every {unit}")
    } else {
        format!("Every {} {unit}s", rule.interval)
    };
    let days: Vec<&str> = WEEKDAYS
        .iter()
        .filter(|(code, _)| rule.by_day.iter().any(|day| day == code))
        .map(|(_, name)| *name)
        .collect();
    let month = rule
        .by_month
        .first()
        .and_then(|month| MONTHS.get(usize::try_from(*month).ok()?.checked_sub(1)?));
    match (month, rule.by_month_day.first()) {
        (Some(month), Some(day)) => words.push_str(&format!(" on {day} {month}")),
        (None, Some(day)) => words.push_str(&format!(" on day {day}")),
        _ if !days.is_empty() => words.push_str(&format!(" on {}", days.join(", "))),
        _ => {}
    }
    match (&rule.until, rule.count) {
        (Some(until), _) => words.push_str(&format!(", until {until}")),
        (None, Some(1)) => words.push_str(", 1 time"),
        (None, Some(count)) => words.push_str(&format!(", {count} times")),
        (None, None) => words.push_str(", with no end"),
    }
    words
}

/// The first three days of the series `draft` writes, as the calendar itself
/// works them out.
pub(super) fn first_dates(draft: &CalendarEventDraftV1) -> Result<String, ToolRefusal> {
    let event = apply_draft("preview", draft, None).map_err(|_| ToolRefusal::Invalid)?;
    let from = event
        .start
        .to_utc()
        .checked_sub(SignedDuration::from_hours(48))
        .map_err(|_| ToolRefusal::Invalid)?;
    let mut found = zephium_calendar::recur::expand(&event, from, Timestamp::MAX, 3).occurrences;
    found.sort_by_key(|item| item.start.to_utc());
    let days: Vec<String> = found
        .iter()
        .take(3)
        .map(|item| item.start.local.strftime("%Y-%m-%d").to_string())
        .collect();
    Ok(days.join(", "))
}

/// The stored parts of one uid in one calendar. A provider may keep each
/// changed date of a series as its own event; those join the series.
pub(super) fn merge_parts(mut parts: Vec<Event>) -> Vec<Event> {
    let Some(home) = parts
        .iter()
        .position(|part| part.recurrence_id.is_none() && part.is_recurring())
    else {
        return parts;
    };
    let mut master = parts.swap_remove(home);
    for part in parts {
        let Some(id) = part.recurrence_id.as_ref() else {
            continue;
        };
        let known = master.overrides.iter().any(|item| {
            item.recurrence_id
                .as_ref()
                .is_some_and(|other| zephium_calendar::recur::same_time(other, id))
        });
        if !known {
            master.overrides.push(part);
        }
    }
    vec![master]
}

pub(super) fn repeats(parts: &[Event]) -> bool {
    parts.len() > 1
        || parts.iter().any(|part| {
            part.is_recurring() || part.recurrence_id.is_some() || !part.overrides.is_empty()
        })
}

pub(super) fn has_guests(parts: &[Event]) -> bool {
    parts.iter().any(|part| {
        !part.attendees.is_empty() || part.overrides.iter().any(|item| !item.attendees.is_empty())
    })
}

/// The day `calendar_list` shows for a start time.
fn shown_date(start: &EventTime, viewer: &TimeZone) -> Date {
    match start.kind {
        TimeKind::Date | TimeKind::Floating => start.local.date(),
        _ => start.to_utc().to_zoned(viewer.clone()).date(),
    }
}

/// The one occurrence on `date`: its `recurrence_id` and it as a lone event.
/// No occurrence is `NotFound`; two on one day cannot be told apart.
pub(super) fn occurrence_on(
    parts: &[Event],
    date: Date,
    viewer: &TimeZone,
) -> Result<(String, Event), ToolRefusal> {
    let midnight = date
        .to_zoned(TimeZone::UTC)
        .map_err(|_| ToolRefusal::Argument("date"))?
        .timestamp();
    let from = midnight
        .checked_sub(SignedDuration::from_hours(48))
        .map_err(|_| ToolRefusal::Argument("date"))?;
    let to = midnight
        .checked_add(SignedDuration::from_hours(72))
        .map_err(|_| ToolRefusal::Argument("date"))?;
    let mut found = Vec::new();
    for part in parts {
        for occurrence in &zephium_calendar::recur::expand(part, from, to, 16).occurrences {
            if shown_date(&occurrence.start, viewer) != date {
                continue;
            }
            let id = occurrence_wire(occurrence, "", None, false, part)
                .recurrence_id
                .ok_or(ToolRefusal::Invalid)?;
            let mut lone = occurrence.event.clone();
            lone.start = occurrence.start.clone();
            lone.end = occurrence.end.clone();
            lone.rrule = None;
            lone.rdates.clear();
            lone.exdates.clear();
            lone.overrides.clear();
            lone.recurrence_id = None;
            found.push((id, lone));
        }
    }
    match found.len() {
        0 => Err(ToolRefusal::NotFound),
        1 => found.pop().ok_or(ToolRefusal::NotFound),
        _ => Err(ToolRefusal::Invalid),
    }
}

/// How many dates a series has, for the card.
pub(super) fn date_count(master: &Event) -> String {
    let endless = master
        .rrule
        .as_deref()
        .is_some_and(|rule| !rule.contains("COUNT=") && !rule.contains("UNTIL="));
    let Ok(from) = master
        .start
        .to_utc()
        .checked_sub(SignedDuration::from_hours(48))
    else {
        return "every date".to_owned();
    };
    if endless {
        return "every date, with no end".to_owned();
    }
    let found = zephium_calendar::recur::expand(master, from, Timestamp::MAX, usize::MAX);
    match (found.truncated, found.occurrences.len()) {
        (true, count) => format!("every date, more than {count}"),
        (false, 1) => "1 date".to_owned(),
        (false, count) => format!("all {count} dates"),
    }
}

/// Where the series starts when one of its dates moves from `was` to `new`:
/// as many days later, at the new time of day.
pub(super) fn shifted_start(first: DateTime, was: DateTime, new: DateTime) -> Option<DateTime> {
    let days = i64::from(was.date().until(new.date()).ok()?.get_days());
    let date = first.date().checked_add(Span::new().days(days)).ok()?;
    Some(date.to_datetime(new.time()))
}

/// The rule after the series start moved from `old` to `new`. A weekly rule on
/// the old weekday follows; any other rule tied to a day refuses another day.
pub(super) fn shifted_rule(rule: &str, old: Date, new: Date) -> Option<String> {
    if old == new {
        return Some(rule.to_owned());
    }
    let mut parts = Vec::new();
    for part in rule.split(';') {
        let (key, value) = part.split_once('=')?;
        match key {
            "BYDAY" if value == weekday_code(old) => {
                parts.push(format!("BYDAY={}", weekday_code(new)));
            }
            "BYDAY" | "BYMONTHDAY" | "BYMONTH" | "BYSETPOS" | "BYYEARDAY" | "BYWEEKNO" => {
                return None;
            }
            _ => parts.push(part.to_owned()),
        }
    }
    Some(parts.join(";"))
}

pub(crate) struct CalendarSeriesTools {
    app: tauri::AppHandle,
}

impl CalendarSeriesTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    Vec::new()
}

impl AppTools for CalendarSeriesTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        let _ = (&self.app, request);
        Box::pin(async { Err(ToolRefusal::Invalid) })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        let _ = (&self.app, request);
        Box::pin(async { Err(ToolRefusal::Invalid) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Tuesday.
    fn start() -> Date {
        "2026-12-08".parse().unwrap()
    }

    fn draft(rule: CalendarRecurrenceV1) -> CalendarEventDraftV1 {
        CalendarEventDraftV1 {
            summary: "x".to_owned(),
            description: String::new(),
            location: String::new(),
            start: "2026-12-08T09:00:00".to_owned(),
            end: "2026-12-08T10:00:00".to_owned(),
            all_day: false,
            tzid: Some("Europe/Berlin".to_owned()),
            rrule: None,
            reminders: Vec::new(),
            recurrence: Some(rule),
            url: None,
            online_meeting: None,
            kind: None,
            attendees: None,
        }
    }

    #[test]
    fn a_rule_is_written_as_the_window_writes_it() {
        let week = parse_repeat(&json!({"every": "week"}), start()).unwrap();
        assert_eq!(week.by_day, ["TU"]);
        let month = parse_repeat(&json!({"every": "month"}), start()).unwrap();
        assert_eq!(month.by_month_day, [8]);
        let year = parse_repeat(&json!({"every": "year"}), start()).unwrap();
        assert_eq!((year.by_month, year.by_month_day), (vec![12], vec![8]));
        let day = parse_repeat(&json!({"every": "day", "interval": 1000}), start()).unwrap();
        assert!(day.by_day.is_empty() && day.interval == 1000);
    }

    #[test]
    fn what_the_window_does_not_offer_is_refused_by_name() {
        for (bad, name) in [
            (json!("week"), "repeat"),
            (json!({"every": "week", "by_set_pos": 1}), "repeat"),
            (json!({}), "repeat.every"),
            (json!({"every": "hour"}), "repeat.every"),
            (json!({"every": "day", "interval": 0}), "repeat.interval"),
            (json!({"every": "day", "interval": 1001}), "repeat.interval"),
            (json!({"every": "day", "count": 0}), "repeat.count"),
            (json!({"every": "day", "count": "3"}), "repeat.count"),
            (
                json!({"every": "day", "until": "2026-12-07"}),
                "repeat.until",
            ),
            (json!({"every": "day", "until": "soon"}), "repeat.until"),
            (
                json!({"every": "day", "count": 2, "until": "2026-12-30"}),
                "repeat.until",
            ),
            (
                json!({"every": "day", "weekdays": ["MO"]}),
                "repeat.weekdays",
            ),
            (json!({"every": "week", "weekdays": []}), "repeat.weekdays"),
            (
                json!({"every": "week", "weekdays": ["2MO"]}),
                "repeat.weekdays",
            ),
            (
                json!({"every": "week", "weekdays": ["MO", "MO"]}),
                "repeat.weekdays",
            ),
        ] {
            assert_eq!(
                parse_repeat(&bad, start()),
                Err(ToolRefusal::Argument(name)),
                "{bad}"
            );
        }
    }

    fn weekly() -> Event {
        let mut event = apply_draft(
            "u",
            &draft(parse_repeat(&json!({"every": "week", "count": 3}), start()).unwrap()),
            None,
        )
        .unwrap();
        event.recurrence_id = None;
        event
    }

    #[test]
    fn one_date_of_a_series_is_found_by_its_day() {
        let parts = merge_parts(vec![weekly()]);
        assert!(repeats(&parts) && !has_guests(&parts));
        let zone = TimeZone::get("Europe/Berlin").unwrap();
        let (id, lone) = occurrence_on(&parts, "2026-12-15".parse().unwrap(), &zone).unwrap();
        assert_eq!(id, "2026-12-15T08:00:00Z");
        assert!(!lone.is_recurring());
        assert_eq!(lone.start.local.to_string(), "2026-12-15T09:00:00");
        assert_eq!(
            occurrence_on(&parts, "2026-12-16".parse().unwrap(), &zone).err(),
            Some(ToolRefusal::NotFound)
        );
        assert_eq!(date_count(&parts[0]), "all 3 dates");
    }

    #[test]
    fn a_moved_date_shifts_the_series_and_its_weekday() {
        let at = |text: &str| text.parse::<DateTime>().unwrap();
        assert_eq!(
            shifted_start(
                at("2026-12-08T09:00"),
                at("2026-12-15T09:00"),
                at("2026-12-16T11:00")
            ),
            Some(at("2026-12-09T11:00"))
        );
        let (tue, wed) = (start(), "2026-12-09".parse().unwrap());
        assert_eq!(
            shifted_rule("FREQ=WEEKLY;BYDAY=TU", tue, wed).as_deref(),
            Some("FREQ=WEEKLY;BYDAY=WE")
        );
        assert_eq!(shifted_rule("FREQ=WEEKLY;BYDAY=TU,TH", tue, wed), None);
        assert_eq!(shifted_rule("FREQ=MONTHLY;BYMONTHDAY=8", tue, wed), None);
    }

    #[test]
    fn the_card_says_the_rule_and_the_first_three_days() {
        let rule = parse_repeat(
            &json!({"every": "week", "interval": 2, "weekdays": ["TH", "TU"], "count": 5}),
            start(),
        )
        .unwrap();
        assert_eq!(
            repeat_words(&rule),
            "Every 2 weeks on Tuesday, Thursday, 5 times"
        );
        assert_eq!(
            first_dates(&draft(rule)).unwrap(),
            "2026-12-08, 2026-12-10, 2026-12-22"
        );
        let two = parse_repeat(&json!({"every": "day", "until": "2026-12-09"}), start()).unwrap();
        assert_eq!(repeat_words(&two), "Every day, until 2026-12-09");
        assert_eq!(first_dates(&draft(two)).unwrap(), "2026-12-08, 2026-12-09");
    }
}
