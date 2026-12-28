//! Calendar reads for Ask Zephium (T-563): `calendar_list` and
//! `calendar_free_slots`. Both read the calendar module's own event listing
//! for the visible calendars, in the time zone the Calendar page uses, and
//! refuse while Calendar is off or a private window is in front. The slot
//! search is a pure, total function (`free_slots`): it never panics on any
//! input and an all-day event does not block a day (the module keeps no
//! busy/free mark, so all-day events are treated as free).

use std::sync::Arc;

use serde_json::{json, Value};
use zephium_calendar::api::CalendarOccurrenceV1;
use zephium_calendar::jiff::civil::{Date, DateTime, Weekday};
use zephium_calendar::jiff::{Span, Timestamp, Zoned};
use zephium_core::ports::store::Store as _;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::calendar_write::MAX_UID;
use super::common::{feature_gate, join_bounded, one_line, private_now, spec};

const LIST: &str = "calendar_list";
const FREE: &str = "calendar_free_slots";
/// Most days `calendar_list` covers, counting both ends.
const LIST_DAYS: i64 = 62;
/// Most days `calendar_free_slots` covers, counting both ends.
const FREE_DAYS: i64 = 14;
const TITLE_CHARS: usize = 100;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "calendar_find",
        action: "list",
        inner: "calendar_list",
        outside: true,
    },
    Row {
        group: "calendar_find",
        action: "free_slots",
        inner: "calendar_free_slots",
        outside: true,
    },
];

pub(crate) struct CalendarReadTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl CalendarReadTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

// -- pure parts --------------------------------------------------------------

/// A strict `YYYY-MM-DD`: exactly ten characters and a real date.
fn parse_date(text: &str) -> Option<Date> {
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

/// Both ends of a range of dates, `to` not before `from` and at most `max_days`
/// days counting both ends.
fn parse_range(args: &Value, max_days: i64) -> Result<(Date, Date), ToolRefusal> {
    let date = |key: &'static str| {
        args.get(key)
            .and_then(Value::as_str)
            .and_then(parse_date)
            .ok_or(ToolRefusal::Argument(key))
    };
    let (from, to) = (date("from")?, date("to")?);
    let days = i64::from((to - from).get_days()) + 1;
    if days < 1 || days > max_days {
        return Err(ToolRefusal::Invalid);
    }
    Ok((from, to))
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ListArgs {
    from: Date,
    to: Date,
    calendar: Option<String>,
    limit: usize,
}

fn parse_list(args: &Value) -> Result<ListArgs, ToolRefusal> {
    if !only_keys(args, &["from", "to", "calendar", "limit"]) {
        return Err(ToolRefusal::Invalid);
    }
    let (from, to) = parse_range(args, LIST_DAYS)?;
    let calendar =
        opt_str_arg(args, "calendar", 64).map_err(|_| ToolRefusal::Argument("calendar"))?;
    if calendar
        .as_deref()
        .is_some_and(|id| id.chars().any(char::is_control))
    {
        return Err(ToolRefusal::Argument("calendar"));
    }
    let limit = match args.get("limit") {
        None | Some(Value::Null) => 25,
        Some(_) => uint_arg(args, "limit", 1, 50).ok_or(ToolRefusal::Argument("limit"))?,
    };
    Ok(ListArgs {
        from,
        to,
        calendar,
        limit: usize::try_from(limit).map_err(|_| ToolRefusal::Argument("limit"))?,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FreeArgs {
    from: Date,
    to: Date,
    minutes: u32,
    limit: usize,
    working_hours_only: bool,
}

fn parse_free(args: &Value) -> Result<FreeArgs, ToolRefusal> {
    if !only_keys(
        args,
        &["from", "to", "minutes", "limit", "working_hours_only"],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let (from, to) = parse_range(args, FREE_DAYS)?;
    let minutes = uint_arg(args, "minutes", 5, 480).ok_or(ToolRefusal::Argument("minutes"))?;
    let limit = match args.get("limit") {
        None | Some(Value::Null) => 5,
        Some(_) => uint_arg(args, "limit", 1, 10).ok_or(ToolRefusal::Argument("limit"))?,
    };
    let working_hours_only = match args.get("working_hours_only") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err(ToolRefusal::Argument("working_hours_only")),
    };
    Ok(FreeArgs {
        from,
        to,
        minutes: u32::try_from(minutes).map_err(|_| ToolRefusal::Argument("minutes"))?,
        limit: usize::try_from(limit).map_err(|_| ToolRefusal::Argument("limit"))?,
        working_hours_only,
    })
}

/// The person's working days and hours, in their zone.
#[derive(Clone, Debug)]
struct WorkWindow {
    zone: zephium_calendar::jiff::tz::TimeZone,
    /// Monday is index 0.
    days: [bool; 7],
    /// Minutes from midnight; the window is `start..end`.
    start: u32,
    end: u32,
}

impl WorkWindow {
    /// From the stored settings. An invalid or missing value falls back to
    /// Monday to Friday, 09:00 to 17:00, as the Calendar page does.
    fn from_settings(
        zone: zephium_calendar::jiff::tz::TimeZone,
        days: Option<&str>,
        start: Option<&str>,
        end: Option<&str>,
    ) -> Self {
        let parsed = days.and_then(|text| {
            let mut seen = [false; 7];
            for part in text.split(',') {
                let digit = part.as_bytes();
                if digit.len() != 1 || !(b'1'..=b'7').contains(&digit[0]) {
                    return None;
                }
                let index = usize::from(digit[0] - b'1');
                if seen[index] {
                    return None;
                }
                seen[index] = true;
            }
            Some(seen)
        });
        let set = parsed.unwrap_or_else(|| {
            let mut weekdays = [false; 7];
            weekdays[..5].fill(true);
            weekdays
        });
        let clock = |text: Option<&str>| {
            let text = text?;
            let (hours, minutes) = text.split_once(':')?;
            (hours.len() == 2 && minutes.len() == 2)
                .then(|| Some(hours.parse::<u32>().ok()? * 60 + minutes.parse::<u32>().ok()?))?
                .filter(|total| *total < 24 * 60 && minutes.parse::<u32>().ok() < Some(60))
        };
        let (mut from, mut to) = (clock(start), clock(end));
        if from.is_none() || to.is_none() || from >= to {
            (from, to) = (Some(9 * 60), Some(17 * 60));
        }
        Self {
            zone,
            days: set,
            start: from.unwrap_or(9 * 60),
            end: to.unwrap_or(17 * 60),
        }
    }
}

fn weekday_index(day: Weekday) -> usize {
    usize::try_from(day.to_monday_zero_offset()).unwrap_or(0)
}

/// Merges `busy` (Unix seconds, any order, overlapping, outside the range or
/// backwards) into sorted, disjoint intervals clipped to `from..to`.
fn merged(busy: &[(i64, i64)], from: i64, to: i64) -> Vec<(i64, i64)> {
    let mut clipped: Vec<(i64, i64)> = busy
        .iter()
        .map(|&(start, end)| (start.max(from), end.min(to)))
        .filter(|&(start, end)| start < end)
        .collect();
    clipped.sort_unstable();
    let mut out: Vec<(i64, i64)> = Vec::with_capacity(clipped.len());
    for (start, end) in clipped {
        match out.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => out.push((start, end)),
        }
    }
    out
}

/// The earliest free slots of at least `minutes` minutes inside `from..to`
/// (Unix seconds), around `busy`, and inside the working window when one is
/// given. Total: it never panics, an empty range or an empty window answers
/// nothing, and a window that does not end after it starts answers nothing.
fn free_slots(
    busy: &[(i64, i64)],
    from: i64,
    to: i64,
    minutes: u32,
    window: Option<&WorkWindow>,
    limit: usize,
) -> Vec<(i64, i64)> {
    if from >= to || limit == 0 || minutes == 0 {
        return Vec::new();
    }
    let need = i64::from(minutes) * 60;
    let busy = merged(busy, from, to);
    // Free spans: the gaps between busy intervals.
    let mut free: Vec<(i64, i64)> = Vec::new();
    let mut at = from;
    for (start, end) in busy {
        if start > at {
            free.push((at, start));
        }
        at = at.max(end);
    }
    if at < to {
        free.push((at, to));
    }
    let spans = match window {
        None => free,
        Some(window) => {
            if window.end <= window.start {
                return Vec::new();
            }
            let mut inside = Vec::new();
            for (start, end) in free {
                inside.extend(within_window(window, start, end));
            }
            inside
        }
    };
    spans
        .into_iter()
        .filter(|&(start, end)| end - start >= need)
        .take(limit)
        .collect()
}

/// The parts of `start..end` that fall in a working day's hours.
fn within_window(window: &WorkWindow, start: i64, end: i64) -> Vec<(i64, i64)> {
    let (Ok(first), Ok(last)) = (
        Timestamp::from_second(start),
        Timestamp::from_second(end.saturating_sub(1).max(start)),
    ) else {
        return Vec::new();
    };
    let mut day = first.to_zoned(window.zone.clone()).date();
    let last_day = last.to_zoned(window.zone.clone()).date();
    let mut out = Vec::new();
    // At most `FREE_DAYS` plus the days a free span can cover: bounded by the
    // caller's range; the counter also bounds a hostile input.
    for _ in 0..400 {
        if day > last_day {
            break;
        }
        if window.days[weekday_index(day.weekday())] {
            let at = |minutes: u32| -> Option<i64> {
                let time = zephium_calendar::jiff::civil::time(
                    i8::try_from(minutes / 60).ok()?,
                    i8::try_from(minutes % 60).ok()?,
                    0,
                    0,
                );
                DateTime::from_parts(day, time)
                    .to_zoned(window.zone.clone())
                    .ok()
                    .map(|zoned| zoned.timestamp().as_second())
            };
            if let (Some(open), Some(close)) = (at(window.start), at(window.end)) {
                let (open, close) = (open.max(start), close.min(end));
                if open < close {
                    out.push((open, close));
                }
            }
        }
        let Ok(next) = day.checked_add(Span::new().days(1)) else {
            break;
        };
        day = next;
    }
    out
}

/// `YYYY-MM-DD HH:MM` of an instant in `zone`.
fn local_text(seconds: i64, zone: &zephium_calendar::jiff::tz::TimeZone) -> String {
    Timestamp::from_second(seconds)
        .map(|at| {
            at.to_zoned(zone.clone())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| "unknown".to_owned())
}

/// The local `date`, `start` and `end` texts of an occurrence in `zone`. All-day
/// events have no times; instants are converted; floating times are already
/// the viewer's wall clock.
fn when_of(
    occurrence: &CalendarOccurrenceV1,
    zone: &zephium_calendar::jiff::tz::TimeZone,
) -> (String, Option<(String, String)>) {
    if occurrence.all_day {
        return (occurrence.start.chars().take(10).collect(), None);
    }
    let local = |text: &str| -> (String, String) {
        if text.ends_with('Z') {
            if let Ok(at) = text.parse::<Timestamp>() {
                let zoned: Zoned = at.to_zoned(zone.clone());
                return (
                    zoned.strftime("%Y-%m-%d").to_string(),
                    zoned.strftime("%H:%M").to_string(),
                );
            }
        }
        let date: String = text.chars().take(10).collect();
        let time: String = text.chars().skip(11).take(5).collect();
        (date, time)
    };
    let (date, start) = local(&occurrence.start);
    let (_, end) = local(&occurrence.end);
    (date, Some((start, end)))
}

/// The uid whole, as `calendar_update` and `calendar_delete` take it, or `-` when
/// it cannot be given back unchanged: empty, longer than `MAX_UID` characters,
/// padded with spaces or holding a control character. A uid is never cut, so no
/// tool is handed the id of a different event.
fn uid_text(uid: &str) -> &str {
    let whole = !uid.is_empty()
        && uid.chars().count() <= MAX_UID
        && uid.trim() == uid
        && !uid.chars().any(char::is_control);
    if whole {
        uid
    } else {
        "-"
    }
}

/// `<date> <start>-<end or all day> | <title> | <calendar name> | <uid or -> <calendar id>`.
pub(super) fn event_line(
    occurrence: &CalendarOccurrenceV1,
    calendar_name: &str,
    zone: &zephium_calendar::jiff::tz::TimeZone,
) -> String {
    let (date, times) = when_of(occurrence, zone);
    let span = match times {
        Some((start, end)) => format!("{start}-{end}"),
        None => "all day".to_owned(),
    };
    format!(
        "{date} {span} | {} | {} | {} {}",
        one_line(&occurrence.summary, TITLE_CHARS),
        one_line(calendar_name, 60),
        uid_text(&occurrence.uid),
        one_line(&occurrence.calendar_id, 64),
    )
}

fn slot_line(slot: (i64, i64), zone: &zephium_calendar::jiff::tz::TimeZone) -> String {
    format!(
        "{} - {}",
        local_text(slot.0, zone),
        local_text(slot.1, zone)
    )
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let date = json!({"type": "string", "maxLength": 10, "description": "YYYY-MM-DD"});
    vec![
        spec(
            LIST,
            "List calendar events in a date range of at most 62 days. One per line as: date start-end | title | calendar | uid calendar id. Times are in the person's time zone.",
            json!({
                "from": date.clone(),
                "to": date.clone(),
                "calendar": {"type": "string", "maxLength": 64},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50}
            }),
            &["from", "to"],
            Source::Calendar,
            Risk::ReadPrivate,
        ),
        spec(
            FREE,
            "Find the earliest free time slots of at least a number of minutes in a date range of at most 14 days, by default inside the person's working hours.",
            json!({
                "from": date.clone(),
                "to": date,
                "minutes": {"type": "integer", "minimum": 5, "maximum": 480},
                "limit": {"type": "integer", "minimum": 1, "maximum": 10},
                "working_hours_only": {"type": "boolean"}
            }),
            &["from", "to", "minutes"],
            Source::Calendar,
            Risk::ReadPrivate,
        ),
    ]
}

/// Gates are applied by the caller; this validates the arguments and describes
/// the call with its dates only.
pub(super) fn check(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
    let (label, from, to) = match tool {
        LIST => {
            let list = parse_list(args)?;
            ("List calendar events", list.from, list.to)
        }
        FREE => {
            let free = parse_free(args)?;
            ("Find free time", free.from, free.to)
        }
        _ => return Err(ToolRefusal::Invalid),
    };
    Ok(ToolPreview {
        label: label.to_owned(),
        rows: vec![
            ("From".to_owned(), from.to_string()),
            ("To".to_owned(), to.to_string()),
        ],
        body: None,
        items: 0,
    })
}

// -- the calendar module -----------------------------------------------------

/// The instants `from` (start of its day) and the start of the day after `to`,
/// in `zone`.
fn bounds(
    from: Date,
    to: Date,
    zone: &zephium_calendar::jiff::tz::TimeZone,
) -> Result<(Timestamp, Timestamp), ToolRefusal> {
    let start = from
        .to_zoned(zone.clone())
        .map_err(|_| ToolRefusal::Invalid)?
        .timestamp();
    let after = to
        .checked_add(Span::new().days(1))
        .map_err(|_| ToolRefusal::Invalid)?
        .to_zoned(zone.clone())
        .map_err(|_| ToolRefusal::Invalid)?
        .timestamp();
    Ok((start, after))
}

impl CalendarReadTools {
    fn gate(&self) -> Result<(), ToolRefusal> {
        private_now()?;
        feature_gate(crate::calendar::ask_enabled())
    }

    /// The occurrences in `from..to` and the calendars' names, read off the
    /// async runtime.
    async fn events(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<(Vec<CalendarOccurrenceV1>, Vec<(String, String)>), ToolRefusal> {
        let service =
            crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)?;
        tokio::task::spawn_blocking(move || {
            let events = service
                .events(from, to)
                .map_err(|_| ToolRefusal::Unavailable)?;
            let names = service
                .calendars()
                .into_iter()
                .map(|calendar| (calendar.id, calendar.name))
                .collect();
            Ok((events.occurrences, names))
        })
        .await
        .map_err(|_| ToolRefusal::Unavailable)?
    }
}

impl AppTools for CalendarReadTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            check(&request.name, &request.args)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            check(&request.name, &request.args)?;
            let zone = zephium_calendar::tz::viewer_zone();
            let content = match request.name.as_str() {
                LIST => {
                    let args = parse_list(&request.args)?;
                    let (from, to) = bounds(args.from, args.to, &zone)?;
                    let (occurrences, names) = self.events(from, to).await?;
                    let lines: Vec<String> = occurrences
                        .iter()
                        .filter(|o| {
                            args.calendar
                                .as_deref()
                                .is_none_or(|id| o.calendar_id == id)
                        })
                        .take(args.limit)
                        .map(|occurrence| {
                            let name = names
                                .iter()
                                .find(|(id, _)| *id == occurrence.calendar_id)
                                .map_or("", |(_, name)| name.as_str());
                            event_line(occurrence, name, &zone)
                        })
                        .collect();
                    if lines.is_empty() {
                        "No events in that range.".to_owned()
                    } else {
                        join_bounded(&lines)
                    }
                }
                FREE => {
                    let args = parse_free(&request.args)?;
                    let (from, to) = bounds(args.from, args.to, &zone)?;
                    let (occurrences, _) = self.events(from, to).await?;
                    // All-day events are free time: the module keeps no busy mark.
                    let busy: Vec<(i64, i64)> = occurrences
                        .iter()
                        .filter(|o| !o.all_day && o.status != "cancelled")
                        .filter_map(|o| {
                            Some((instant_of(&o.start, &zone)?, instant_of(&o.end, &zone)?))
                        })
                        .collect();
                    let window = args.working_hours_only.then(|| {
                        let store = &self.store;
                        WorkWindow::from_settings(
                            zone.clone(),
                            store.app_setting("calendar.work_days").as_deref(),
                            store.app_setting("calendar.work_start").as_deref(),
                            store.app_setting("calendar.work_end").as_deref(),
                        )
                    });
                    let slots = free_slots(
                        &busy,
                        from.as_second(),
                        to.as_second(),
                        args.minutes,
                        window.as_ref(),
                        args.limit,
                    );
                    if slots.is_empty() {
                        "No free slot of that length in that range.".to_owned()
                    } else {
                        let lines: Vec<String> =
                            slots.iter().map(|slot| slot_line(*slot, &zone)).collect();
                        join_bounded(&lines)
                    }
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

/// An occurrence time as Unix seconds: an instant (`...Z`), or a floating
/// wall-clock time in `zone`.
fn instant_of(text: &str, zone: &zephium_calendar::jiff::tz::TimeZone) -> Option<i64> {
    if text.ends_with('Z') {
        return text.parse::<Timestamp>().ok().map(|at| at.as_second());
    }
    text.parse::<DateTime>()
        .ok()?
        .to_zoned(zone.clone())
        .ok()
        .map(|zoned| zoned.timestamp().as_second())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_calendar::jiff::tz::TimeZone;

    fn utc() -> TimeZone {
        TimeZone::UTC
    }

    fn ts(text: &str) -> i64 {
        text.parse::<Timestamp>().unwrap().as_second()
    }

    fn weekdays() -> WorkWindow {
        WorkWindow::from_settings(utc(), Some("1,2,3,4,5"), Some("09:00"), Some("17:00"))
    }

    // 2026-12-07 is a Monday.
    const MON: &str = "2026-12-07";

    #[test]
    fn an_empty_calendar_without_a_window_is_one_free_span() {
        let (from, to) = (ts("2026-12-07T00:00:00Z"), ts("2026-12-08T00:00:00Z"));
        assert_eq!(free_slots(&[], from, to, 30, None, 5), vec![(from, to)]);
    }

    #[test]
    fn a_working_window_keeps_only_monday_to_friday_nine_to_five() {
        // Friday 2026-12-11 to Monday 2026-12-14, whole days.
        let (from, to) = (ts("2026-12-11T00:00:00Z"), ts("2026-12-15T00:00:00Z"));
        let slots = free_slots(&[], from, to, 60, Some(&weekdays()), 10);
        assert_eq!(
            slots,
            vec![
                (ts("2026-12-11T09:00:00Z"), ts("2026-12-11T17:00:00Z")),
                (ts("2026-12-14T09:00:00Z"), ts("2026-12-14T17:00:00Z")),
            ]
        );
    }

    #[test]
    fn overlapping_and_unsorted_meetings_are_merged() {
        let from = ts("2026-12-07T09:00:00Z");
        let to = ts("2026-12-07T17:00:00Z");
        let busy = [
            (ts("2026-12-07T13:00:00Z"), ts("2026-12-07T14:00:00Z")),
            (ts("2026-12-07T10:00:00Z"), ts("2026-12-07T11:30:00Z")),
            (ts("2026-12-07T11:00:00Z"), ts("2026-12-07T12:00:00Z")),
        ];
        assert_eq!(
            free_slots(&busy, from, to, 30, None, 10),
            vec![
                (ts("2026-12-07T09:00:00Z"), ts("2026-12-07T10:00:00Z")),
                (ts("2026-12-07T12:00:00Z"), ts("2026-12-07T13:00:00Z")),
                (ts("2026-12-07T14:00:00Z"), ts("2026-12-07T17:00:00Z")),
            ]
        );
    }

    #[test]
    fn a_meeting_touching_the_range_edge_and_intervals_outside_it_are_clipped() {
        let from = ts("2026-12-07T09:00:00Z");
        let to = ts("2026-12-07T12:00:00Z");
        let busy = [
            (ts("2026-12-07T08:00:00Z"), ts("2026-12-07T09:30:00Z")),
            (ts("2026-12-07T11:30:00Z"), ts("2026-12-07T13:00:00Z")),
            (ts("2026-12-06T00:00:00Z"), ts("2026-12-06T23:00:00Z")),
            (ts("2026-12-08T00:00:00Z"), ts("2026-12-08T01:00:00Z")),
            (50, 10),
        ];
        assert_eq!(
            free_slots(&busy, from, to, 30, None, 10),
            vec![(ts("2026-12-07T09:30:00Z"), ts("2026-12-07T11:30:00Z"))]
        );
    }

    #[test]
    fn a_slot_shorter_than_the_request_is_not_returned_and_the_limit_holds() {
        let from = ts("2026-12-07T09:00:00Z");
        let to = ts("2026-12-07T12:00:00Z");
        let busy = [
            (ts("2026-12-07T09:20:00Z"), ts("2026-12-07T10:00:00Z")),
            (ts("2026-12-07T10:10:00Z"), ts("2026-12-07T10:30:00Z")),
        ];
        let slots = free_slots(&busy, from, to, 30, None, 10);
        assert_eq!(
            slots,
            vec![(ts("2026-12-07T10:30:00Z"), ts("2026-12-07T12:00:00Z"))]
        );
        let all_day = free_slots(&[], from, ts("2026-12-07T21:00:00Z"), 5, None, 1);
        assert_eq!(all_day.len(), 1);
        let many = free_slots(
            &[
                (ts("2026-12-07T09:30:00Z"), ts("2026-12-07T10:00:00Z")),
                (ts("2026-12-07T10:30:00Z"), ts("2026-12-07T11:00:00Z")),
            ],
            from,
            to,
            10,
            None,
            2,
        );
        assert_eq!(many.len(), 2);
        assert_eq!(many[0].0, from);
    }

    #[test]
    fn degenerate_input_never_panics_and_answers_nothing() {
        let window = weekdays();
        let t = ts("2026-12-07T09:00:00Z");
        assert!(free_slots(&[], t, t, 30, None, 5).is_empty());
        assert!(free_slots(&[], t + 100, t, 30, None, 5).is_empty());
        assert!(free_slots(&[], t, t + 3_600, 30, None, 0).is_empty());
        assert!(free_slots(&[], t, t + 3_600, 0, None, 5).is_empty());
        assert!(free_slots(&[], i64::MIN, i64::MAX, 30, Some(&window), 5).len() <= 5);
        assert!(free_slots(&[(i64::MIN, i64::MAX)], i64::MIN, i64::MAX, 30, None, 5).is_empty());
        assert!(free_slots(&[], i64::MAX - 1, i64::MAX, 1, Some(&window), 5).is_empty());
    }

    #[test]
    fn a_window_that_does_not_end_after_it_starts_gives_no_slots() {
        let crossing = WorkWindow {
            zone: utc(),
            days: [true; 7],
            start: 22 * 60,
            end: 2 * 60,
        };
        let (from, to) = (ts("2026-12-07T00:00:00Z"), ts("2026-12-09T00:00:00Z"));
        assert!(free_slots(&[], from, to, 30, Some(&crossing), 5).is_empty());
        let empty = WorkWindow {
            end: 22 * 60,
            ..crossing
        };
        assert!(free_slots(&[], from, to, 30, Some(&empty), 5).is_empty());
    }

    #[test]
    fn settings_that_do_not_parse_fall_back_to_the_calendar_page_defaults() {
        let window = WorkWindow::from_settings(utc(), Some("9,x"), Some("25:00"), Some("17:00"));
        assert_eq!(window.days, [true, true, true, true, true, false, false]);
        assert_eq!((window.start, window.end), (9 * 60, 17 * 60));
        let window = WorkWindow::from_settings(utc(), Some("6,7"), Some("08:30"), Some("12:00"));
        assert_eq!(window.days, [false, false, false, false, false, true, true]);
        assert_eq!((window.start, window.end), (8 * 60 + 30, 12 * 60));
        let window = WorkWindow::from_settings(utc(), None, Some("18:00"), Some("09:00"));
        assert_eq!((window.start, window.end), (9 * 60, 17 * 60));
    }

    #[test]
    fn a_range_is_refused_when_too_long_backwards_or_not_a_date() {
        let ok = |from: &str, to: &str| parse_list(&json!({"from": from, "to": to}));
        assert!(ok("2026-12-01", "2026-12-01").is_ok());
        assert!(ok("2026-12-01", "2027-01-31").is_ok(), "62 days");
        assert_eq!(
            ok("2026-12-01", "2027-02-01"),
            Err(ToolRefusal::Invalid),
            "63 days"
        );
        assert_eq!(ok("2026-12-05", "2026-12-04"), Err(ToolRefusal::Invalid));
        for bad in [
            "2026-13-40",
            "2026-02-30",
            "2026-1-1",
            "2026-12-01T00:00",
            "",
            "tomorrow",
            "20261201",
        ] {
            assert_eq!(
                ok(bad, "2026-12-31"),
                Err(ToolRefusal::Argument("from")),
                "{bad}"
            );
        }
        assert_eq!(
            parse_list(&json!({"from": "2026-12-01"})),
            Err(ToolRefusal::Argument("to"))
        );
        assert_eq!(
            parse_list(&json!({"from": "2026-12-01", "to": "2026-12-02", "extra": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn list_and_free_limits_are_bounded() {
        let base = json!({"from": MON, "to": "2026-12-08"});
        assert_eq!(parse_list(&base).unwrap().limit, 25);
        for (limit, ok) in [(0, false), (1, true), (50, true), (51, false)] {
            let mut args = base.clone();
            args["limit"] = json!(limit);
            assert_eq!(parse_list(&args).is_ok(), ok, "list {limit}");
        }
        for (minutes, ok) in [(4, false), (5, true), (480, true), (481, false)] {
            let mut args = base.clone();
            args["minutes"] = json!(minutes);
            assert_eq!(parse_free(&args).is_ok(), ok, "minutes {minutes}");
        }
        let mut args = base.clone();
        args["minutes"] = json!(30);
        let free = parse_free(&args).unwrap();
        assert_eq!((free.limit, free.working_hours_only), (5, true));
        args["limit"] = json!(11);
        assert_eq!(parse_free(&args), Err(ToolRefusal::Argument("limit")));
        args["limit"] = json!(10);
        args["working_hours_only"] = json!("no");
        assert_eq!(
            parse_free(&args),
            Err(ToolRefusal::Argument("working_hours_only"))
        );
        let long = json!({"from": MON, "to": "2026-12-21", "minutes": 30});
        assert_eq!(parse_free(&long), Err(ToolRefusal::Invalid), "15 days");
        assert!(parse_free(&json!({"from": MON, "to": "2026-12-20", "minutes": 30})).is_ok());
        assert_eq!(
            parse_free(&json!({"from": MON, "to": MON})),
            Err(ToolRefusal::Argument("minutes"))
        );
    }

    #[test]
    fn the_preview_shows_the_dates_only() {
        let preview = check(LIST, &json!({"from": MON, "to": "2026-12-09"})).unwrap();
        assert_eq!(preview.label, "List calendar events");
        assert_eq!(
            preview.rows,
            [
                ("From".to_owned(), MON.to_owned()),
                ("To".to_owned(), "2026-12-09".to_owned())
            ]
        );
        assert_eq!(
            check(FREE, &json!({"from": MON, "to": MON, "minutes": 30}))
                .unwrap()
                .label,
            "Find free time"
        );
        assert_eq!(
            check("calendar_delete", &json!({})),
            Err(ToolRefusal::Invalid)
        );
    }

    fn occurrence(all_day: bool, start: &str, end: &str, summary: &str) -> CalendarOccurrenceV1 {
        CalendarOccurrenceV1 {
            calendar_id: "cal-1".to_owned(),
            uid: "uid-9".to_owned(),
            recurrence_id: None,
            summary: summary.to_owned(),
            description: String::new(),
            location: String::new(),
            start: start.to_owned(),
            end: end.to_owned(),
            all_day,
            tzid: None,
            color: None,
            status: "confirmed".to_owned(),
            kind: None,
            recurring: false,
            read_only: false,
            url: None,
            organizer: None,
            attendees: Vec::new(),
            reminders: Vec::new(),
            series_start: None,
            series_end: None,
            series_tzid: None,
            rrule: None,
            recurrence: None,
        }
    }

    #[test]
    fn an_event_line_is_in_the_viewers_zone_and_on_one_line() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let timed = occurrence(
            false,
            "2026-12-07T08:00:00Z",
            "2026-12-07T09:30:00Z",
            "Stand\nup",
        );
        assert_eq!(
            event_line(&timed, "Work", &berlin),
            "2026-12-07 09:00-10:30 | Stand up | Work | uid-9 cal-1"
        );
        let floating = occurrence(false, "2026-12-07T09:00:00", "2026-12-07T10:00:00", "Walk");
        assert!(event_line(&floating, "Home", &berlin).starts_with("2026-12-07 09:00-10:00 | Walk"));
        let day = occurrence(true, "2026-12-07", "2026-12-08", "Holiday");
        assert!(event_line(&day, "Home", &berlin).starts_with("2026-12-07 all day | Holiday"));
    }

    #[test]
    fn a_uid_is_printed_whole_up_to_the_bound_and_a_dash_past_it() {
        use super::super::calendar_write::parse_delete;
        let mut event = occurrence(
            false,
            "2026-12-07T08:00:00Z",
            "2026-12-07T09:30:00Z",
            "Long",
        );
        // 140 characters: longer than the old 120-character cut.
        let long = "u".repeat(140);
        event.uid = long.clone();
        let line = event_line(&event, "Work", &utc());
        assert!(line.ends_with(&format!(" | {long} cal-1")), "{line}");
        assert_eq!(
            parse_delete(&json!({"uid": long.clone(), "calendar": "cal-1"})),
            Ok((long.clone(), "cal-1".to_owned()))
        );
        event.uid = "u".repeat(MAX_UID);
        let bound = event_line(&event, "Work", &utc());
        assert!(bound.ends_with(&format!(" | {} cal-1", "u".repeat(MAX_UID))));
        event.uid = "u".repeat(MAX_UID + 1);
        assert!(event_line(&event, "Work", &utc()).ends_with(" | - cal-1"));
        event.uid = "a\tb".to_owned();
        assert!(event_line(&event, "Work", &utc()).ends_with(" | - cal-1"));
        event.uid = String::new();
        assert!(event_line(&event, "Work", &utc()).ends_with(" | - cal-1"));
    }

    #[test]
    fn both_tools_are_closed_private_reads_of_calendar() {
        for tool in tool_specs() {
            assert_eq!(tool.source, Source::Calendar);
            assert_eq!(tool.risk, Risk::ReadPrivate);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
    }
}
