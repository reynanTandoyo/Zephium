//! Microsoft Graph calendars (`/me/calendars`, `/me/calendarView/delta`,
//! `/me/events`).
//!
//! Reading uses the **expanded** view: `calendarView/delta` returns every
//! occurrence in a window as its own event, exceptions and cancelled
//! occurrences already applied by Exchange, so recurrence needs no local
//! interpretation and a removed occurrence is simply a removed event. Each
//! instance is cached as a plain event keyed by its Graph id; instances of a
//! series carry the series id as UID and the original start as RECURRENCE-ID.
//! Series masters are understood when they appear (a create response, for
//! example): their `recurrence` pattern maps to an RRULE and back, and
//! cancelled occurrences become EXDATEs. The window is re-read from scratch
//! about every ninety days (a delta link keeps its original window).

use super::{
    clip, encode_segment, hex_color, id_ok, parse_json, year_ok, Api, Delta, Item, RemoteCalendar,
    MAX_CALENDARS_PER_ACCOUNT, MAX_DESCRIPTION_BYTES, MAX_LOCATION_BYTES, MAX_PAGES,
    MAX_SUMMARY_CHARS, MAX_TOKEN_BYTES,
};
use crate::api::CalendarRecurrenceV1;
use crate::error::{CalendarError, Result};
use crate::http::{check_status, HttpRequest, HttpResponse, Method};
use crate::ical;
use crate::model::{Alarm, Event, EventKind, EventStatus, EventTime, PartStat, Person, TimeKind};
use crate::recurrence;
use crate::tz;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use url::Url;

/// Root of the API; every address this module builds starts here.
pub const API_ROOT: &str = "https://graph.microsoft.com/v1.0";
const HOST: &str = "graph.microsoft.com";
/// How far back and ahead the expanded window reaches.
const WINDOW_PAST_DAYS: i64 = 180;
const WINDOW_FUTURE_DAYS: i64 = 365;
/// A saved delta link whose window ends sooner than this is dropped.
const RESYNC_BEFORE_END_DAYS: i64 = 270;
const TOKEN_PREFIX: &str = "g4";
const PREFER: &str =
    "odata.maxpagesize=100, outlook.timezone=\"UTC\", outlook.body-content-type=\"text\"";

#[derive(Debug, Default, Deserialize)]
struct GDateTime {
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
    #[serde(rename = "timeZone")]
    time_zone: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GAddress {
    name: Option<String>,
    address: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GRecipient {
    #[serde(rename = "emailAddress")]
    email: Option<GAddress>,
}

#[derive(Debug, Default, Deserialize)]
struct GResponse {
    response: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GAttendee {
    #[serde(rename = "emailAddress")]
    email: Option<GAddress>,
    status: Option<GResponse>,
}

#[derive(Debug, Default, Deserialize)]
struct GBody {
    content: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GLocation {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GMeeting {
    #[serde(rename = "joinUrl")]
    join_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GPattern {
    #[serde(rename = "type")]
    kind: Option<String>,
    interval: Option<u32>,
    #[serde(rename = "daysOfWeek", default)]
    days_of_week: Vec<String>,
    #[serde(rename = "dayOfMonth")]
    day_of_month: Option<i32>,
    month: Option<u32>,
    index: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct GRange {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "endDate")]
    end_date: Option<String>,
    #[serde(rename = "numberOfOccurrences")]
    count: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
struct GRecurrence {
    pattern: Option<GPattern>,
    range: Option<GRange>,
}

#[derive(Debug, Default, Deserialize)]
struct GEvent {
    id: String,
    #[serde(rename = "@odata.etag")]
    etag: Option<String>,
    #[serde(rename = "@removed")]
    removed: Option<Value>,
    subject: Option<String>,
    body: Option<GBody>,
    start: Option<GDateTime>,
    end: Option<GDateTime>,
    #[serde(rename = "isAllDay")]
    is_all_day: Option<bool>,
    #[serde(rename = "isCancelled")]
    is_cancelled: Option<bool>,
    location: Option<GLocation>,
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "seriesMasterId")]
    series_master_id: Option<String>,
    #[serde(rename = "originalStart")]
    original_start: Option<String>,
    recurrence: Option<GRecurrence>,
    #[serde(rename = "cancelledOccurrences", default)]
    cancelled_occurrences: Vec<String>,
    organizer: Option<GRecipient>,
    #[serde(default)]
    attendees: Vec<GAttendee>,
    #[serde(rename = "isReminderOn")]
    is_reminder_on: Option<bool>,
    #[serde(rename = "reminderMinutesBeforeStart")]
    reminder_minutes: Option<i64>,
    #[serde(rename = "onlineMeeting")]
    online_meeting: Option<GMeeting>,
    #[serde(rename = "showAs")]
    show_as: Option<String>,
}

// -- reading ------------------------------------------------------------------

fn time(value: &GDateTime, all_day: bool) -> Option<EventTime> {
    let text = value.date_time.as_deref()?;
    let local: DateTime = text.parse().ok()?;
    if !year_ok(i32::from(local.year())) {
        return None;
    }
    if all_day {
        return Some(EventTime::date(local.date()));
    }
    let zone = value.time_zone.as_deref().unwrap_or("UTC").trim();
    if zone.eq_ignore_ascii_case("UTC") {
        return Some(EventTime {
            kind: TimeKind::Utc,
            local,
        });
    }
    Some(EventTime {
        kind: TimeKind::Zoned(tz::resolve(zone)?),
        local,
    })
}

fn person(address: &GAddress) -> Option<(String, Option<String>)> {
    let email = address.address.as_deref()?.trim();
    if email.is_empty() || email.len() > 320 || email.chars().any(char::is_control) {
        return None;
    }
    let name = address
        .name
        .as_deref()
        .map(|name| clip(name.trim(), 200))
        .filter(|name| !name.is_empty());
    Some((email.to_owned(), name))
}

const DAYS: [(&str, &str); 7] = [
    ("monday", "MO"),
    ("tuesday", "TU"),
    ("wednesday", "WE"),
    ("thursday", "TH"),
    ("friday", "FR"),
    ("saturday", "SA"),
    ("sunday", "SU"),
];
const INDEXES: [(&str, i32); 5] = [
    ("first", 1),
    ("second", 2),
    ("third", 3),
    ("fourth", 4),
    ("last", -1),
];

fn day_code(name: &str) -> Option<&'static str> {
    DAYS.iter()
        .find(|(long, _)| long.eq_ignore_ascii_case(name))
        .map(|(_, code)| *code)
}

fn day_name(code: &str) -> Option<&'static str> {
    DAYS.iter()
        .find(|(_, short)| short.eq_ignore_ascii_case(code))
        .map(|(long, _)| *long)
}

/// A Graph `recurrence` as an RRULE value for a series starting at `start`;
/// `None` for a pattern this model cannot hold.
fn rrule_from(recurrence: &GRecurrence, start: &EventTime) -> Option<String> {
    let pattern = recurrence.pattern.as_ref()?;
    let range = recurrence.range.as_ref()?;
    let kind = pattern.kind.as_deref()?;
    let indexed_day = |day: &str| -> Option<String> {
        let index = INDEXES
            .iter()
            .find(|(name, _)| {
                pattern
                    .index
                    .as_deref()
                    .is_some_and(|i| i.eq_ignore_ascii_case(name))
            })?
            .1;
        Some(format!("{index}{}", day_code(day)?))
    };
    let mut rule = CalendarRecurrenceV1 {
        freq: String::new(),
        interval: pattern.interval.unwrap_or(1),
        count: None,
        until: None,
        by_day: Vec::new(),
        by_month_day: Vec::new(),
        by_month: Vec::new(),
        custom: false,
    };
    match kind {
        "daily" => "daily".clone_into(&mut rule.freq),
        "weekly" => {
            "weekly".clone_into(&mut rule.freq);
            rule.by_day = pattern
                .days_of_week
                .iter()
                .map(|day| day_code(day).map(str::to_owned))
                .collect::<Option<_>>()?;
        }
        "absoluteMonthly" => {
            "monthly".clone_into(&mut rule.freq);
            rule.by_month_day = vec![pattern.day_of_month?];
        }
        "relativeMonthly" => {
            "monthly".clone_into(&mut rule.freq);
            let [day] = pattern.days_of_week.as_slice() else {
                return None;
            };
            rule.by_day = vec![indexed_day(day)?];
        }
        "absoluteYearly" => {
            "yearly".clone_into(&mut rule.freq);
            rule.by_month = vec![pattern.month?];
            rule.by_month_day = vec![pattern.day_of_month?];
        }
        "relativeYearly" => {
            "yearly".clone_into(&mut rule.freq);
            rule.by_month = vec![pattern.month?];
            let [day] = pattern.days_of_week.as_slice() else {
                return None;
            };
            rule.by_day = vec![indexed_day(day)?];
        }
        _ => return None,
    }
    match range.kind.as_deref() {
        Some("numbered") => rule.count = Some(range.count?),
        Some("endDate") => {
            let end = range.end_date.as_deref()?;
            Date::strptime("%Y-%m-%d", end).ok()?;
            rule.until = Some(end.to_owned());
        }
        _ => {}
    }
    recurrence::build(&rule, start).ok()
}

/// The Graph `recurrence` for an RRULE value of a series starting at `start`.
/// Rules Graph cannot express (several month days, BYSETPOS, ...) are
/// [`CalendarError::Unsupported`].
pub fn recurrence_json(rule: &str, start: &EventTime) -> Result<Value> {
    let described = recurrence::describe(rule, start).ok_or(CalendarError::Unsupported)?;
    if described.custom {
        return Err(CalendarError::Unsupported);
    }
    let interval = described.interval;
    let own_day =
        |date: Date| DAYS[usize::try_from(date.weekday().to_monday_zero_offset()).unwrap_or(0)].0;
    let indexed = |code: &str| -> Result<(String, &'static str)> {
        if !code.is_ascii() {
            return Err(CalendarError::Unsupported);
        }
        let digits = code.trim_start_matches(['+', '-']);
        let (number, day) = digits.split_at(digits.len().saturating_sub(2));
        let negative = code.starts_with('-');
        let index = if negative {
            "last"
        } else {
            INDEXES
                .iter()
                .find(|(_, value)| number.parse::<i32>().ok() == Some(*value))
                .map(|(name, _)| *name)
                .ok_or(CalendarError::Unsupported)?
        };
        Ok((
            index.to_owned(),
            day_name(day).ok_or(CalendarError::Unsupported)?,
        ))
    };
    let date = start.local.date();
    let month = described
        .by_month
        .first()
        .copied()
        .unwrap_or_else(|| u32::try_from(date.month()).unwrap_or(1));
    if described.by_month.len() > 1 || described.by_month_day.len() > 1 {
        return Err(CalendarError::Unsupported);
    }
    let day_of_month = match described.by_month_day.first() {
        Some(day) if *day > 0 => *day,
        Some(_) => return Err(CalendarError::Unsupported),
        None => i32::from(date.day()),
    };
    let pattern = match described.freq.as_str() {
        "daily" => json!({"type": "daily", "interval": interval}),
        "weekly" => {
            let days: Vec<&str> = if described.by_day.is_empty() {
                vec![own_day(date)]
            } else {
                described
                    .by_day
                    .iter()
                    .map(|code| {
                        if code.len() == 2 {
                            day_name(code).ok_or(CalendarError::Unsupported)
                        } else {
                            Err(CalendarError::Unsupported)
                        }
                    })
                    .collect::<Result<_>>()?
            };
            json!({"type": "weekly", "interval": interval, "daysOfWeek": days,
                   "firstDayOfWeek": "monday"})
        }
        "monthly" => match described.by_day.as_slice() {
            [] => json!({"type": "absoluteMonthly", "interval": interval,
                         "dayOfMonth": day_of_month}),
            [code] => {
                let (index, day) = indexed(code)?;
                json!({"type": "relativeMonthly", "interval": interval,
                       "daysOfWeek": [day], "index": index})
            }
            _ => return Err(CalendarError::Unsupported),
        },
        "yearly" => match described.by_day.as_slice() {
            [] => json!({"type": "absoluteYearly", "interval": interval,
                         "month": month, "dayOfMonth": day_of_month}),
            [code] => {
                let (index, day) = indexed(code)?;
                json!({"type": "relativeYearly", "interval": interval, "month": month,
                       "daysOfWeek": [day], "index": index})
            }
            _ => return Err(CalendarError::Unsupported),
        },
        _ => return Err(CalendarError::Unsupported),
    };
    let start_date = date.strftime("%Y-%m-%d").to_string();
    let zone = match &start.kind {
        TimeKind::Zoned(zone) => zone.iana_name().unwrap_or("UTC"),
        _ => "UTC",
    };
    let range = match (&described.count, &described.until) {
        (Some(count), _) => json!({"type": "numbered", "startDate": start_date,
                                   "numberOfOccurrences": count, "recurrenceTimeZone": zone}),
        (None, Some(until)) => json!({"type": "endDate", "startDate": start_date,
                                      "endDate": clip(until, 10), "recurrenceTimeZone": zone}),
        (None, None) => json!({"type": "noEnd", "startDate": start_date,
                               "recurrenceTimeZone": zone}),
    };
    Ok(json!({"pattern": pattern, "range": range}))
}

fn convert(g: &GEvent) -> Option<Event> {
    let all_day = g.is_all_day == Some(true);
    let start = time(g.start.as_ref()?, all_day)?;
    let end = g
        .end
        .as_ref()
        .and_then(|end| time(end, all_day))
        .filter(|end| end.to_utc() >= start.to_utc())
        .unwrap_or_else(|| start.clone());
    // A date range needs at least one day.
    let end = if all_day && end.local <= start.local {
        EventTime::date(start.local.date().tomorrow().ok()?)
    } else {
        end
    };
    let organizer = g
        .organizer
        .as_ref()
        .and_then(|recipient| recipient.email.as_ref())
        .and_then(person)
        .map(|(email, name)| Person {
            email,
            name,
            partstat: PartStat::Accepted,
        });
    let mut event = Event {
        uid: g.id.clone(),
        summary: clip(g.subject.as_deref().unwrap_or("").trim(), MAX_SUMMARY_CHARS),
        description: clip(
            g.body
                .as_ref()
                .and_then(|body| body.content.as_deref())
                .unwrap_or(""),
            MAX_DESCRIPTION_BYTES,
        ),
        location: clip(
            g.location
                .as_ref()
                .and_then(|location| location.display_name.as_deref())
                .unwrap_or("")
                .trim(),
            MAX_LOCATION_BYTES,
        ),
        start,
        end,
        status: match g.show_as.as_deref() {
            Some("tentative") => EventStatus::Tentative,
            _ => EventStatus::Confirmed,
        },
        kind: if g.show_as.as_deref() == Some("oof") {
            EventKind::OutOfOffice
        } else {
            EventKind::Default
        },
        organizer,
        attendees: g
            .attendees
            .iter()
            .filter_map(|attendee| {
                let (email, name) = person(attendee.email.as_ref()?)?;
                Some(Person {
                    email,
                    name,
                    partstat: match attendee
                        .status
                        .as_ref()
                        .and_then(|status| status.response.as_deref())
                    {
                        Some("accepted" | "organizer") => PartStat::Accepted,
                        Some("declined") => PartStat::Declined,
                        Some("tentativelyAccepted") => PartStat::Tentative,
                        _ => PartStat::NeedsAction,
                    },
                })
            })
            .take(ical::MAX_ATTENDEES)
            .collect(),
        alarms: g
            .reminder_minutes
            .filter(|minutes| g.is_reminder_on == Some(true) && (0..=40_320).contains(minutes))
            .map(|minutes| Alarm {
                minutes_before: minutes,
                from_end: false,
                action: "DISPLAY".to_owned(),
            })
            .into_iter()
            .collect(),
        url: g
            .online_meeting
            .as_ref()
            .and_then(|meeting| meeting.join_url.as_deref())
            .filter(|link| link.starts_with("https://") && link.len() <= 2_000)
            .map(str::to_owned),
        sequence: 0,
        rrule: None,
        rdates: Vec::new(),
        exdates: Vec::new(),
        recurrence_id: None,
        overrides: Vec::new(),
    };
    if g.kind.as_deref() == Some("seriesMaster") {
        event.rrule = g
            .recurrence
            .as_ref()
            .and_then(|recurrence| rrule_from(recurrence, &event.start));
        if event.rrule.is_some() {
            for text in g.cancelled_occurrences.iter().take(ical::MAX_LIST) {
                // "OID.<series id>.<yyyy-MM-dd>": the day names the occurrence.
                let Some(day) = text.get(text.len().saturating_sub(10)..) else {
                    continue;
                };
                let Ok(date) = Date::strptime("%Y-%m-%d", day) else {
                    continue;
                };
                if !year_ok(i32::from(date.year())) {
                    continue;
                }
                event.exdates.push(if event.start.is_date() {
                    EventTime::date(date)
                } else {
                    EventTime {
                        kind: event.start.kind.clone(),
                        local: date.to_datetime(event.start.local.time()),
                    }
                });
            }
        }
    } else if matches!(g.kind.as_deref(), Some("occurrence" | "exception")) {
        if let Some(series_id) = g.series_master_id.as_deref().filter(|id| id_ok(id)) {
            let original = g
                .original_start
                .as_deref()
                .and_then(|raw| raw.parse::<Timestamp>().ok())
                .filter(|utc| year_ok(i32::from(utc.to_zoned(TimeZone::UTC).year())))
                .map(|utc| {
                    if all_day {
                        EventTime::date(utc.to_zoned(TimeZone::UTC).date())
                    } else {
                        EventTime::utc(utc)
                    }
                });
            // A moved date sometimes comes without its original start. Its own
            // start then stands for its place, so it still goes with the series;
            // a place the cache knows wins, see `keep_places` (T-1438).
            event.uid = series_id.to_owned();
            event.recurrence_id = original.or_else(|| Some(event.start.clone()));
        }
    }
    Some(event)
}

/// Turns one event resource (or `@removed` stub) into an item; `None` for
/// data that cannot be understood.
pub fn parse_event(value: &Value) -> Option<Item> {
    let g: GEvent = serde_json::from_value(value.clone()).ok()?;
    if !id_ok(&g.id) {
        return None;
    }
    if g.removed.is_some() || g.is_cancelled == Some(true) {
        return Some(Item::Gone { href: g.id });
    }
    Some(Item::Event {
        href: g.id.clone(),
        etag: g.etag.clone().filter(|etag| etag.len() <= 1_024),
        event: convert(&g)?,
    })
}

// -- paging ---------------------------------------------------------------------

/// A link the server sent is followed only on Graph's own host.
fn trusted_link(link: &str) -> Result<Url> {
    let url = Url::parse(link).map_err(|_| CalendarError::Server)?;
    if url.scheme() != "https"
        || url.host_str() != Some(HOST)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(CalendarError::Server);
    }
    Ok(url)
}

#[derive(Default, Deserialize)]
struct Page {
    #[serde(default)]
    value: Vec<Value>,
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
    #[serde(rename = "@odata.deltaLink")]
    delta_link: Option<String>,
}

fn get(url: Url) -> HttpRequest {
    HttpRequest::new(Method::Get, url)
        .header("accept", "application/json")
        .header("prefer", PREFER)
}

/// The URL of a calendar's collection.
pub fn calendar_url(id: &str) -> String {
    format!("{API_ROOT}/me/calendars/{}", encode_segment(id))
}

fn owned_calendar(calendar_url: &str) -> Result<()> {
    if calendar_url.starts_with(&format!("{API_ROOT}/me/calendars/")) {
        Ok(())
    } else {
        Err(CalendarError::InvalidInput)
    }
}

#[derive(Deserialize)]
struct CalendarEntry {
    id: String,
    name: Option<String>,
    #[serde(rename = "hexColor")]
    hex_color: Option<String>,
    #[serde(rename = "canEdit")]
    can_edit: Option<bool>,
    owner: Option<GAddress>,
}

/// Lists the calendars of the signed-in account.
pub async fn calendars(api: &Api<'_>) -> Result<Vec<RemoteCalendar>> {
    let mut out = Vec::new();
    let mut url = Url::parse(&format!("{API_ROOT}/me/calendars?%24top=100"))
        .map_err(|_| CalendarError::Server)?;
    for _ in 0..MAX_PAGES {
        let response = api.call(get(url.clone())).await?;
        check_status(response.status)?;
        let page: Page = parse_json(&response)?;
        for value in &page.value {
            let Ok(entry) = serde_json::from_value::<CalendarEntry>(value.clone()) else {
                continue;
            };
            if !id_ok(&entry.id) {
                continue;
            }
            if out.len() >= MAX_CALENDARS_PER_ACCOUNT {
                return Err(CalendarError::Limit);
            }
            out.push(RemoteCalendar {
                url: calendar_url(&entry.id),
                name: entry
                    .name
                    .as_deref()
                    .map(|name| clip(name.trim(), 200))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| "Calendar".to_owned()),
                color: entry.hex_color.as_deref().and_then(hex_color),
                read_only: entry.can_edit != Some(true),
                owner: entry
                    .owner
                    .as_ref()
                    .and_then(person)
                    .map(|(address, _)| address),
            });
        }
        match page.next_link {
            Some(link) => url = trusted_link(&link)?,
            None => return Ok(out),
        }
    }
    Err(CalendarError::Limit)
}

// -- sync ------------------------------------------------------------------------

fn window(now: Timestamp) -> (Timestamp, Timestamp) {
    (
        now - SignedDuration::from_hours(24 * WINDOW_PAST_DAYS),
        now + SignedDuration::from_hours(24 * WINDOW_FUTURE_DAYS),
    )
}

/// A stored token is `g4|<window end, unix seconds>|<delta link>`; it is used
/// while the window still reaches far enough ahead.
fn saved_link(token: Option<&str>, now: Timestamp) -> Option<Url> {
    let mut parts = token?.splitn(3, '|');
    if parts.next()? != TOKEN_PREFIX {
        return None;
    }
    let end: i64 = parts.next()?.parse().ok()?;
    if end - now.as_second() < 86_400 * RESYNC_BEFORE_END_DAYS {
        return None;
    }
    trusted_link(parts.next()?).ok()
}

struct Expired;

/// What one read brought, by kind: written to the diagnostic log, so a live
/// check shows whether an event was never sent or could not be read.
#[derive(Default)]
struct Counts {
    single: usize,
    of_series: usize,
    with_place: usize,
    removed: usize,
    unreadable: usize,
}

impl Counts {
    fn add(&mut self, value: &Value) {
        if parse_event(value).is_none() {
            self.unreadable += 1;
        } else if value.get("@removed").is_some() {
            self.removed += 1;
        } else if value.get("seriesMasterId").is_some_and(Value::is_string) {
            self.of_series += 1;
            self.with_place +=
                usize::from(value.get("originalStart").is_some_and(Value::is_string));
        } else {
            self.single += 1;
        }
    }

    fn note(&self, read: &str) {
        crate::diagnostics::note(format_args!(
            "calendar: microsoft read={read} single={} of_series={} with_place={} removed={} unreadable={}",
            self.single, self.of_series, self.with_place, self.removed, self.unreadable
        ));
    }
}

/// The id of an entry that has to be read by its id: a personal account names
/// single events, moved dates and series among the changes without their times
/// (FND-359), and a moved date can lack its original start.
fn incomplete(value: &Value) -> Option<String> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let nameless = value.get("start").is_none() && value.get("@removed").is_none();
    let unplaced = text("type") == Some("exception") && text("originalStart").is_none();
    text("id")
        .filter(|id| (nameless || unplaced) && id_ok(id))
        .map(str::to_owned)
}

/// Reads all pages from `url`. The second value names the entries that came
/// incomplete.
async fn pages(
    api: &Api<'_>,
    mut url: Url,
    window_end: Timestamp,
    incremental: bool,
) -> Result<std::result::Result<(Delta, Vec<String>), Expired>> {
    let mut open = Vec::new();
    let mut counts = Counts::default();
    let mut delta = Delta {
        full: !incremental,
        ..Delta::default()
    };
    for _ in 0..MAX_PAGES {
        let response = api.call(get(url.clone())).await?;
        // A delta link that expired answers 410 (`syncStateNotFound`).
        if response.status == 410 && incremental {
            return Ok(Err(Expired));
        }
        check_status(response.status)?;
        let page: Page = parse_json(&response)?;
        for value in &page.value {
            counts.add(value);
            open.extend(incomplete(value));
            delta.items.extend(parse_event(value));
        }
        if delta.items.len() > ical::MAX_EVENTS {
            return Err(CalendarError::Limit);
        }
        if let Some(link) = page.next_link {
            url = trusted_link(&link)?;
            continue;
        }
        if let Some(link) = page.delta_link {
            trusted_link(&link)?;
            let token = format!("{TOKEN_PREFIX}|{}|{link}", window_end.as_second());
            delta.next_token = (token.len() <= MAX_TOKEN_BYTES).then_some(token);
        }
        counts.note(if incremental { "changes" } else { "window" });
        return Ok(Ok((delta, open)));
    }
    Err(CalendarError::Limit)
}

/// Reads the changes since `token`, or the expanded window when there is no
/// usable token. A delta link the provider no longer knows (`410`) falls back
/// to reading the window again; the result is then marked [`Delta::full`].
///
/// A full read takes its events from the plain `calendarView`: the first round
/// of the delta names single events only by id (FND-359), so it only
/// gives the link the next sync goes on from. It is read first, so a change
/// between the two reads comes again with that link.
pub async fn sync(
    api: &Api<'_>,
    calendar_url: &str,
    token: Option<&str>,
    now: Timestamp,
) -> Result<Delta> {
    owned_calendar(calendar_url)?;
    let (from, to) = window(now);
    if let Some(link) = saved_link(token, now) {
        let end = token
            .and_then(|token| token.split('|').nth(1))
            .and_then(|end| end.parse::<i64>().ok())
            .and_then(|end| Timestamp::from_second(end).ok())
            .unwrap_or(to);
        if let Ok((mut delta, open)) = pages(api, link, end, true).await? {
            // More than this is quicker, and complete, as a full read.
            if open.len() <= MAX_ENTRY_READS {
                complete(api, &mut delta.items, &open).await?;
                name_occurrences(api, &mut delta.items).await;
                return Ok(delta);
            }
        }
    }
    let first = window_url(&format!("{calendar_url}/calendarView/delta"), from, to)?;
    let Ok((start, _)) = pages(api, first, to, false).await? else {
        return Err(CalendarError::Server);
    };
    let mut view = window_url(&format!("{calendar_url}/calendarView"), from, to)?;
    view.query_pairs_mut().append_pair("$top", "100");
    let Ok((mut delta, _)) = pages(api, view, to, false).await? else {
        return Err(CalendarError::Server);
    };
    delta.next_token = start.next_token;
    name_occurrences(api, &mut delta.items).await;
    Ok(delta)
}

fn window_url(address: &str, from: Timestamp, to: Timestamp) -> Result<Url> {
    let mut url = Url::parse(address).map_err(|_| CalendarError::InvalidInput)?;
    url.query_pairs_mut()
        .append_pair(
            "startDateTime",
            &from
                .to_zoned(TimeZone::UTC)
                .strftime("%Y-%m-%dT%H:%M:%SZ")
                .to_string(),
        )
        .append_pair(
            "endDateTime",
            &to.to_zoned(TimeZone::UTC)
                .strftime("%Y-%m-%dT%H:%M:%SZ")
                .to_string(),
        );
    Ok(url)
}

/// Reads each entry in `open` by its id and puts what the server has in its
/// place. A series itself is left out: its dates come one by one. A server that
/// is busy fails the sync, so the same changes are asked for again.
async fn complete(api: &Api<'_>, items: &mut Vec<Item>, open: &[String]) -> Result<()> {
    let mut counts = Counts::default();
    for id in open {
        let response = api.call(get(event_url(id)?)).await?;
        let read = match response.status {
            404 | 410 => Some(Item::Gone { href: id.clone() }),
            429 | 500.. => return Err(CalendarError::Server),
            _ => parse_json::<Value>(&response).ok().and_then(|value| {
                counts.add(&value);
                let series = value.get("type").and_then(Value::as_str) == Some("seriesMaster");
                if series {
                    None
                } else {
                    parse_event(&value)
                }
            }),
        };
        let read = match read {
            Some(Item::Event { etag, event, .. }) => Item::Event {
                href: id.clone(),
                etag,
                event,
            },
            Some(Item::Gone { .. }) => Item::Gone { href: id.clone() },
            _ => continue,
        };
        items.retain(|item| !matches!(item, Item::Event { href, .. } if href == id));
        items.push(read);
    }
    if !open.is_empty() {
        counts.note("by_id");
    }
    Ok(())
}

/// Whether the server no longer has the series `id`. Anything but a clear
/// answer counts as still there.
pub async fn series_is_gone(api: &Api<'_>, id: &str) -> bool {
    let Ok(url) = event_url(id) else {
        return false;
    };
    match api.call(get(url)).await {
        Ok(response) if matches!(response.status, 404 | 410) => true,
        Ok(response) => matches!(item_of(&response), Ok(Item::Gone { .. })),
        Err(_) => false,
    }
}

/// Entries of one round of changes read by their id.
const MAX_ENTRY_READS: usize = 64;
/// Series read per sync to name their occurrences.
const MAX_SERIES_READS: usize = 64;

/// The delta of a calendar view sends the occurrences of a series stripped
/// (id, type, times and series only) and usually without the series itself
/// (T-1433). Each such series is read once and its occurrences take what they
/// lack from it. A series that cannot be read leaves them as they are.
async fn name_occurrences(api: &Api<'_>, items: &mut [Item]) {
    let sent: HashSet<String> = items
        .iter()
        .filter_map(|item| match item {
            Item::Event { href, event, .. } if event.is_recurring() => Some(href.clone()),
            _ => None,
        })
        .collect();
    let mut read: HashMap<String, Option<Event>> = HashMap::new();
    for item in items {
        let Item::Event { event, .. } = item else {
            continue;
        };
        if event.recurrence_id.is_none() || !event.summary.is_empty() || sent.contains(&event.uid) {
            continue;
        }
        if !read.contains_key(&event.uid) {
            if read.len() >= MAX_SERIES_READS {
                continue;
            }
            let series = read_event(api, &event.uid).await.ok();
            read.insert(event.uid.clone(), series);
        }
        if let Some(Some(series)) = read.get(&event.uid) {
            take_from_series(event, series);
        }
    }
}

async fn read_event(api: &Api<'_>, id: &str) -> Result<Event> {
    match item_of(&api.call(get(event_url(id)?)).await?)? {
        Item::Event { event, .. } => Ok(event),
        _ => Err(CalendarError::NotFound),
    }
}

/// Fills what a stripped occurrence lacks. Its own times stay, except that a
/// day of an all-day series sent as midnight-to-midnight UTC is all-day again.
fn take_from_series(event: &mut Event, series: &Event) {
    event.summary.clone_from(&series.summary);
    if event.description.is_empty() {
        event.description.clone_from(&series.description);
    }
    if event.location.is_empty() {
        event.location.clone_from(&series.location);
    }
    if event.organizer.is_none() {
        event.organizer.clone_from(&series.organizer);
    }
    if event.attendees.is_empty() {
        event.attendees.clone_from(&series.attendees);
    }
    if event.url.is_none() {
        event.url.clone_from(&series.url);
    }
    if event.alarms.is_empty() {
        event.alarms.clone_from(&series.alarms);
    }
    let midnight = |time: &EventTime| {
        time.kind == TimeKind::Utc && time.local.time() == jiff::civil::Time::MIN
    };
    if series.start.is_date() && midnight(&event.start) && midnight(&event.end) {
        event.start = EventTime::date(event.start.local.date());
        event.end = EventTime::date(event.end.local.date());
    }
}

// -- writing ---------------------------------------------------------------------

fn time_json(time: &EventTime) -> Value {
    let zone = match &time.kind {
        TimeKind::Zoned(zone) => zone.iana_name().unwrap_or("UTC"),
        _ => "UTC",
    };
    json!({
        "dateTime": time.local.strftime("%Y-%m-%dT%H:%M:%S").to_string(),
        "timeZone": zone,
    })
}

/// The JSON body that writes `event`. `series` adds the repeat rule (only
/// possible when creating; an existing occurrence keeps its series).
pub fn event_body(event: &Event, series: bool) -> Result<Value> {
    patch_body(event, series, true, false, !event.attendees.is_empty())
}

/// The guest list of `event` (T-718); Microsoft sends the invitations.
fn guest_fields(body: &mut Value, event: &Event) {
    body["attendees"] = Value::Array(
        event
            .attendees
            .iter()
            .map(|person| {
                let mut address = json!({ "address": person.email });
                if let Some(name) = &person.name {
                    address["name"] = json!(name);
                }
                json!({ "emailAddress": address, "type": "required" })
            })
            .collect(),
    );
}

/// `showAs` for `event`: `oof` while away, `busy` when it stops being away
/// (`was_away`), else left as the server has it. Microsoft has no focus time.
fn show_as(body: &mut Value, event: &Event, was_away: bool) -> Result<()> {
    match event.kind {
        EventKind::OutOfOffice => body["showAs"] = json!("oof"),
        EventKind::FocusTime => return Err(CalendarError::Unsupported),
        EventKind::Default if was_away => body["showAs"] = json!("busy"),
        EventKind::Default => {}
    }
    Ok(())
}

fn patch_body(
    event: &Event,
    series: bool,
    include_description: bool,
    was_away: bool,
    guests: bool,
) -> Result<Value> {
    let reminder = event
        .alarms
        .iter()
        .find(|alarm| !alarm.from_end && alarm.minutes_before >= 0);
    let mut body = json!({
        "subject": event.summary,
        "start": time_json(&event.start),
        "end": time_json(&event.end),
        "isAllDay": event.start.is_date(),
        "location": {"displayName": event.location},
        "isReminderOn": reminder.is_some(),
    });
    if include_description {
        body["body"] = json!({"contentType": "text", "content": event.description});
    }
    if let Some(alarm) = reminder {
        body["reminderMinutesBeforeStart"] = json!(alarm.minutes_before);
    }
    show_as(&mut body, event, was_away)?;
    if guests {
        guest_fields(&mut body, event);
    }
    if series {
        if let Some(rule) = &event.rrule {
            body["recurrence"] = recurrence_json(rule, &event.start)?;
        }
    }
    Ok(body)
}

fn json_request(method: Method, url: Url, body: &Value) -> Result<HttpRequest> {
    let bytes = serde_json::to_vec(body).map_err(|_| CalendarError::InvalidInput)?;
    let mut request = get(url).body("application/json", bytes);
    request.method = method;
    Ok(request)
}

fn item_of(response: &HttpResponse) -> Result<Item> {
    check_status(response.status)?;
    let value: Value = parse_json(response)?;
    parse_event(&value).ok_or(CalendarError::Parse)
}

fn event_url(id: &str) -> Result<Url> {
    if !id_ok(id) {
        return Err(CalendarError::InvalidInput);
    }
    Url::parse(&format!("{API_ROOT}/me/events/{}", encode_segment(id)))
        .map_err(|_| CalendarError::InvalidInput)
}

/// The JSON body that updates the shared fields of a series master
/// (`subject`, `body`, `location`, `isReminderOn`, `reminderMinutesBeforeStart`).
pub fn series_body(event: &Event) -> Result<Value> {
    series_patch_body(event, true, false, false)
}

fn series_patch_body(
    event: &Event,
    include_description: bool,
    was_away: bool,
    guests: bool,
) -> Result<Value> {
    let reminder = event
        .alarms
        .iter()
        .find(|alarm| !alarm.from_end && alarm.minutes_before >= 0);
    let mut body = json!({
        "subject": event.summary,
        "location": {"displayName": event.location},
        "isReminderOn": reminder.is_some(),
    });
    if include_description {
        body["body"] = json!({"contentType": "text", "content": event.description});
    }
    if let Some(alarm) = reminder {
        body["reminderMinutesBeforeStart"] = json!(alarm.minutes_before);
    }
    show_as(&mut body, event, was_away)?;
    if guests {
        guest_fields(&mut body, event);
    }
    Ok(body)
}

/// Creates an event. A series comes back as its master, which the caller must
/// not cache (the expanded instances arrive with the next sync).
/// `meeting` asks for an online meeting through the calendar's own default
/// provider (Teams for work and school accounts).
pub async fn create(
    api: &Api<'_>,
    calendar_url: &str,
    event: &Event,
    meeting: bool,
) -> Result<Item> {
    owned_calendar(calendar_url)?;
    let url =
        Url::parse(&format!("{calendar_url}/events")).map_err(|_| CalendarError::InvalidInput)?;
    let mut body = event_body(event, true)?;
    if meeting {
        body["isOnlineMeeting"] = json!(true);
    }
    let request = json_request(Method::Post, url, &body)?;
    item_of(&api.call(request).await?)
}

/// Changes one event or occurrence (`id` is the cached Graph event id).
/// `include_description` is `false` when the notes did not change, so long
/// descriptions are not overwritten with a clipped copy.
/// `was_away` is `true` when the stored event is out of office; `guests`
/// when the guest list changed and goes with the change.
pub async fn update(
    api: &Api<'_>,
    id: &str,
    event: &Event,
    include_description: bool,
    was_away: bool,
    guests: bool,
) -> Result<Item> {
    let request = json_request(
        Method::Patch,
        event_url(id)?,
        &patch_body(event, false, include_description, was_away, guests)?,
    )?;
    item_of(&api.call(request).await?)
}

/// Changes the shared fields of a series master (`series_id` is its Graph id).
pub async fn update_series(
    api: &Api<'_>,
    series_id: &str,
    event: &Event,
    include_description: bool,
    was_away: bool,
    guests: bool,
) -> Result<()> {
    let request = json_request(
        Method::Patch,
        event_url(series_id)?,
        &series_patch_body(event, include_description, was_away, guests)?,
    )?;
    check_status(api.call(request).await?.status)
}

/// Deletes one event or occurrence.
pub async fn delete(api: &Api<'_>, id: &str) -> Result<()> {
    let response = api
        .call(HttpRequest::new(Method::Delete, event_url(id)?))
        .await?;
    match response.status {
        404 | 410 => Ok(()),
        _ => check_status(response.status),
    }
}

/// Finds the Graph id of an event in `calendar_url` with `iCalUId == uid`, if any.
pub async fn find_by_ical_uid(
    api: &Api<'_>,
    calendar_url: &str,
    uid: &str,
) -> Result<Option<String>> {
    owned_calendar(calendar_url)?;
    if !id_ok(uid) {
        return Err(CalendarError::InvalidInput);
    }
    let mut url =
        Url::parse(&format!("{calendar_url}/events")).map_err(|_| CalendarError::InvalidInput)?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair(
            "$filter",
            &format!("iCalUId eq '{}'", uid.replace('\'', "''")),
        );
        query.append_pair("$select", "id");
        query.append_pair("$top", "1");
    }
    let response = api.call(get(url)).await?;
    check_status(response.status)?;
    let page: Page = parse_json(&response)?;
    Ok(page
        .value
        .iter()
        .filter_map(|value| value.get("id").and_then(Value::as_str))
        .find(|id| id_ok(id))
        .map(str::to_owned))
}

/// Answers an invited event (`accept`, `tentativelyAccept`, or `decline`)
/// without Exchange sending its own response email (`sendResponse: false`).
pub async fn respond(api: &Api<'_>, id: &str, partstat: PartStat) -> Result<()> {
    let action = match partstat {
        PartStat::Accepted => "accept",
        PartStat::Tentative => "tentativelyAccept",
        PartStat::Declined => "decline",
        PartStat::NeedsAction | PartStat::Delegated => return Err(CalendarError::InvalidInput),
    };
    let base = event_url(id)?;
    let url = Url::parse(&format!("{base}/{action}")).map_err(|_| CalendarError::InvalidInput)?;
    let request = json_request(Method::Post, url, &json!({ "sendResponse": false }))?;
    check_status(api.call(request).await?.status)
}
