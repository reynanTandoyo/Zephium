//! Wire types shared with the desktop IPC (exported to TypeScript) and the
//! conversions between them and the iCalendar model.

use crate::error::{CalendarError, Result};
use crate::model::{Alarm, Event, EventKind, EventStatus, EventTime, PartStat, Person, TimeKind};
use crate::recur::{self, Occurrence};
use crate::tz;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// Where a calendar comes from.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CalendarAccountKindV1 {
    /// A CalDAV server with a user name and password.
    Caldav,
    /// A read-only `.ics` address.
    Subscription,
    /// Google Calendar (API v3) with an OAuth sign-in.
    Google,
    /// Microsoft 365 / Outlook.com calendars (Microsoft Graph) with an OAuth
    /// sign-in.
    Microsoft,
}

impl CalendarAccountKindV1 {
    /// Google and Microsoft accounts sign in with OAuth.
    pub fn is_oauth(self) -> bool {
        matches!(self, Self::Google | Self::Microsoft)
    }
}

/// The OAuth client an account signed in with. Holds no secret: the refresh
/// token and an optional client secret live in the OS vault.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarOAuthV1 {
    /// The client (application) ID the person registered.
    pub client_id: String,
    /// Microsoft tenant, when one was given.
    pub tenant: Option<String>,
}

/// A CalDAV, Google or Microsoft account, or an ICS subscription. Never holds
/// a secret.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarAccountV1 {
    /// Stable id.
    pub id: String,
    /// Account or subscription kind.
    pub kind: CalendarAccountKindV1,
    /// Display name.
    pub name: String,
    /// Server or feed address.
    pub server_url: String,
    /// CalDAV user name, or the signed-in address of an OAuth account.
    pub username: Option<String>,
    /// Present for Google and Microsoft accounts.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub oauth: Option<CalendarOAuthV1>,
}

/// One calendar of an account.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarV1 {
    /// Stable id.
    pub id: String,
    /// Owning account.
    pub account_id: String,
    /// Collection address.
    pub url: String,
    /// Display name.
    pub name: String,
    /// `#RRGGBB`.
    pub color: Option<String>,
    /// Events cannot be changed.
    pub read_only: bool,
    /// Shown in `calendar_events`.
    pub visible: bool,
}

/// Where a login address was found.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarDiscoveryV1 {
    /// Address to sign in at.
    pub server_url: String,
    /// Suggested user name (the email address when one was given).
    pub username: String,
}

/// A person on an event.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarPersonV1 {
    /// Address.
    pub email: String,
    /// Display name.
    pub name: Option<String>,
    /// `needs_action`, `accepted`, `declined`, `tentative` or `delegated`.
    pub partstat: String,
}

/// One concrete instance of an event.
///
/// `start`/`end` are `YYYY-MM-DD` for all-day events, `YYYY-MM-DDTHH:MM:SSZ`
/// for instants, and `YYYY-MM-DDTHH:MM:SS` for floating (viewer-local) times.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarOccurrenceV1 {
    /// Calendar holding the event.
    pub calendar_id: String,
    /// Event UID.
    pub uid: String,
    /// Start of this instance in its series, same format as `start`.
    pub recurrence_id: Option<String>,
    /// Title.
    pub summary: String,
    /// Notes.
    pub description: String,
    /// Place.
    pub location: String,
    /// Start.
    pub start: String,
    /// End (exclusive for all-day).
    pub end: String,
    /// Whole-day event.
    pub all_day: bool,
    /// IANA zone of the event, when it has one.
    pub tzid: Option<String>,
    /// Calendar colour.
    pub color: Option<String>,
    /// `none`, `confirmed`, `tentative` or `cancelled`.
    pub status: String,
    /// `out_of_office` or `focus_time`; absent for an ordinary event (T-721).
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub kind: Option<String>,
    /// The event repeats.
    pub recurring: bool,
    /// The calendar is read-only.
    pub read_only: bool,
    /// Link (for example a meeting).
    pub url: Option<String>,
    /// Organizer.
    pub organizer: Option<CalendarPersonV1>,
    /// Attendees.
    pub attendees: Vec<CalendarPersonV1>,
    /// Reminders as minutes before the start.
    pub reminders: Vec<i32>,
    /// Series only: start of the whole series (the master event), same
    /// format as `start`; with `series_end` and `series_tzid` it is what an
    /// edit of the whole series sends back as `start`, `end` and `tzid`.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub series_start: Option<String>,
    /// Series only: end of the series' first instance, same format as `end`.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub series_end: Option<String>,
    /// Series only: IANA zone of the series, when it has one.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub series_tzid: Option<String>,
    /// Series only: the RRULE value as stored, for rules `recurrence` cannot
    /// express.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub rrule: Option<String>,
    /// Series only: the repeat rule in simple form; absent when the rule is
    /// outside daily/weekly/monthly/yearly.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub recurrence: Option<CalendarRecurrenceV1>,
}

/// A repeat rule in simple form. Part of an occurrence (read) and of a draft
/// (write): when a draft carries it, it replaces the draft's `rrule`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarRecurrenceV1 {
    /// `daily`, `weekly`, `monthly` or `yearly`.
    pub freq: String,
    /// Every n-th period, 1 to 1000.
    pub interval: u32,
    /// Stop after this many instances (1 to 1000); excludes `until`.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub count: Option<u32>,
    /// Last day or instant: `YYYY-MM-DD` (the whole day counts),
    /// `YYYY-MM-DDTHH:MM:SSZ` or `YYYY-MM-DDTHH:MM:SS` (wall clock).
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub until: Option<String>,
    /// Weekdays `MO`..`SU`; monthly and yearly rules may prefix a number
    /// from 1 to 5 or a sign (`2TU`, `-1FR`).
    #[serde(default)]
    pub by_day: Vec<String>,
    /// Days of the month, 1 to 31 or -31 to -1.
    #[serde(default)]
    pub by_month_day: Vec<i32>,
    /// Months, 1 to 12.
    #[serde(default)]
    pub by_month: Vec<u32>,
    /// Read only: the stored rule has parts this description cannot express
    /// (for example BYSETPOS); send `rrule` back to keep it as it is.
    #[serde(default)]
    pub custom: bool,
}

/// Occurrences across the visible calendars.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarEventsV1 {
    /// Sorted by start.
    pub occurrences: Vec<CalendarOccurrenceV1>,
    /// A size limit cut the list short.
    pub truncated: bool,
}

/// Fields the user edits. Times are `YYYY-MM-DD` (all-day, `end` exclusive) or
/// `YYYY-MM-DDTHH:MM:SS`: wall-clock in `tzid` when given, UTC with a `Z`
/// suffix, otherwise floating.
#[derive(Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarEventDraftV1 {
    /// Title.
    pub summary: String,
    /// Notes.
    pub description: String,
    /// Place.
    pub location: String,
    /// Start.
    pub start: String,
    /// End.
    pub end: String,
    /// Whole-day event.
    pub all_day: bool,
    /// IANA zone for wall-clock times.
    pub tzid: Option<String>,
    /// RRULE value such as `FREQ=WEEKLY;BYDAY=MO`.
    pub rrule: Option<String>,
    /// Reminders as minutes before the start.
    pub reminders: Vec<u32>,
    /// Repeat rule in simple form; replaces `rrule` when present.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub recurrence: Option<CalendarRecurrenceV1>,
    /// Link.
    pub url: Option<String>,
    /// Asks Google or Microsoft to add a video call (Meet or Teams) when the
    /// event is created. Refused for CalDAV and when changing an event.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub online_meeting: Option<bool>,
    /// `default`, `out_of_office` or `focus_time` (T-721); absent keeps the
    /// event's kind. Google sets it only when the event is created, and
    /// Microsoft has no focus time: both are refused there.
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub kind: Option<String>,
    /// Guest addresses (T-718); absent keeps the event's guests. A guest
    /// already on the event keeps their reply; a new one awaits it. Google
    /// and Microsoft send the invitations; a CalDAV server sends them when
    /// it schedules (RFC 6638).
    #[serde(default)]
    #[cfg_attr(feature = "ipc-types", specta(optional))]
    pub attendees: Option<Vec<String>>,
}

/// Most guests a draft may list.
pub const MAX_DRAFT_GUESTS: usize = 100;

/// A plain `local@domain` address, without spaces or the characters that
/// would break an iCalendar or JSON field.
pub(crate) fn guest_address_ok(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    (3..=254).contains(&email.len())
        && !local.is_empty()
        && local.len() <= 64
        && domain.contains('.')
        && !domain.contains('@')
        && !domain.starts_with(['.', '-'])
        && !domain.ends_with(['.', '-'])
        && !email.chars().any(|ch| {
            ch.is_whitespace()
                || ch.is_control()
                || matches!(
                    ch,
                    '<' | '>' | '(' | ')' | '[' | ']' | '\\' | ',' | ';' | ':' | '"'
                )
        })
}

/// The draft's guests, cleaned: lower-case, without `mailto:`, each once.
fn clean_guests(list: &[String]) -> Result<Vec<String>> {
    if list.len() > MAX_DRAFT_GUESTS {
        return Err(CalendarError::InvalidInput);
    }
    let mut out: Vec<String> = Vec::new();
    for raw in list {
        let email = crate::invite::normalize_address(raw);
        if !guest_address_ok(&email) {
            return Err(CalendarError::InvalidInput);
        }
        if !out.contains(&email) {
            out.push(email);
        }
    }
    Ok(out)
}

/// `true` when `new` lists other guests than `old`, in any order.
pub fn guests_changed(old: &Event, new: &Event) -> bool {
    let set = |event: &Event| {
        let mut list: Vec<String> = event
            .attendees
            .iter()
            .map(|person| crate::invite::normalize_address(&person.email))
            .collect();
        list.sort();
        list.dedup();
        list
    };
    set(old) != set(new)
}

/// What an `.ics` import did (T-728).
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarImportV1 {
    /// Events written to the calendar.
    pub added: u32,
    /// Events left out: already there, refused by the server, or over the cap.
    pub skipped: u32,
}

/// An event on a calendar.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarEventRefV1 {
    /// Calendar id.
    pub calendar_id: String,
    /// Event UID.
    pub uid: String,
}

/// What one calendar's refresh did.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarSyncOutcomeV1 {
    /// Calendar id.
    pub calendar_id: String,
    /// Why it failed, when it did.
    pub error: Option<CalendarError>,
}

/// Result of a refresh.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(feature = "ipc-types", derive(specta::Type))]
pub struct CalendarSyncReportV1 {
    /// One entry per calendar that was refreshed.
    pub outcomes: Vec<CalendarSyncOutcomeV1>,
}

// -- conversions -------------------------------------------------------------

pub(crate) fn format_time(time: &EventTime) -> String {
    match &time.kind {
        TimeKind::Date => time.local.strftime("%Y-%m-%d").to_string(),
        TimeKind::Floating => time.local.strftime("%Y-%m-%dT%H:%M:%S").to_string(),
        _ => time
            .to_utc()
            .to_zoned(TimeZone::UTC)
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string(),
    }
}

fn person(value: &crate::model::Person) -> CalendarPersonV1 {
    CalendarPersonV1 {
        email: value.email.clone(),
        name: value.name.clone(),
        partstat: value.partstat.as_str().to_owned(),
    }
}

/// Builds the wire form of one occurrence; `master` is the series the
/// occurrence belongs to (the event itself when it does not repeat). An
/// override stored without its master is reported as one occurrence of a
/// series, without series fields.
pub fn occurrence_wire(
    occurrence: &Occurrence<'_>,
    calendar_id: &str,
    color: Option<&str>,
    read_only: bool,
    master: &Event,
) -> CalendarOccurrenceV1 {
    let event = occurrence.event;
    let lone_instance = !master.is_recurring() && event.recurrence_id.is_some();
    let recurring = master.is_recurring() || lone_instance;
    let series = master.is_recurring().then_some(master);
    CalendarOccurrenceV1 {
        calendar_id: calendar_id.to_owned(),
        uid: event.uid.clone(),
        recurrence_id: occurrence
            .instance
            .as_ref()
            .or_else(|| event.recurrence_id.as_ref().filter(|_| lone_instance))
            .map(format_time),
        summary: event.summary.clone(),
        description: event.description.clone(),
        location: event.location.clone(),
        start: format_time(&occurrence.start),
        end: format_time(&occurrence.end),
        all_day: occurrence.start.is_date(),
        tzid: match &occurrence.start.kind {
            TimeKind::Zoned(zone) => Some(zone.iana_name().unwrap_or("UTC").to_owned()),
            _ => None,
        },
        color: color.map(str::to_owned),
        status: event.status.as_str().to_owned(),
        kind: (event.kind != EventKind::Default).then(|| event.kind.as_str().to_owned()),
        recurring,
        read_only,
        url: event.url.clone(),
        organizer: event.organizer.as_ref().map(person),
        attendees: event.attendees.iter().map(person).collect(),
        reminders: event
            .alarms
            .iter()
            .filter(|alarm| !alarm.from_end)
            .filter_map(|alarm| i32::try_from(alarm.minutes_before).ok())
            .collect(),
        series_start: series.map(|master| format_time(&master.start)),
        series_end: series.map(|master| format_time(&master.end)),
        series_tzid: series.and_then(|master| match &master.start.kind {
            TimeKind::Zoned(zone) => Some(zone.iana_name().unwrap_or("UTC").to_owned()),
            _ => None,
        }),
        rrule: series.and_then(|master| master.rrule.clone()),
        recurrence: series.and_then(|master| {
            master
                .rrule
                .as_deref()
                .and_then(|rule| crate::recurrence::describe(rule, &master.start))
        }),
    }
}

pub(crate) fn parse_draft_time(text: &str, all_day: bool, tzid: Option<&str>) -> Result<EventTime> {
    let text = text.trim();
    if all_day {
        let date = Date::strptime("%Y-%m-%d", text).map_err(|_| CalendarError::InvalidInput)?;
        return Ok(EventTime::date(date));
    }
    let is_utc = text.ends_with(['Z', 'z']);
    let local = DateTime::strptime("%Y-%m-%dT%H:%M:%S", text.trim_end_matches(['Z', 'z']))
        .map_err(|_| CalendarError::InvalidInput)?;
    match (tzid, is_utc) {
        (Some(name), false) => Ok(EventTime {
            kind: TimeKind::Zoned(tz::resolve(name).ok_or(CalendarError::InvalidInput)?),
            local,
        }),
        (Some(name), true) => {
            let zone = tz::resolve(name).ok_or(CalendarError::InvalidInput)?;
            let instant = TimeZone::UTC
                .to_ambiguous_timestamp(local)
                .compatible()
                .map_err(|_| CalendarError::InvalidInput)?;
            Ok(EventTime {
                local: instant.to_zoned(zone.clone()).datetime(),
                kind: TimeKind::Zoned(zone),
            })
        }
        (None, true) => Ok(EventTime {
            kind: TimeKind::Utc,
            local,
        }),
        (None, false) => Ok(EventTime {
            kind: TimeKind::Floating,
            local,
        }),
    }
}

const MAX_DRAFT_TEXT: usize = 100_000;

/// Applies `draft` to `base` (an existing master) or builds a new event.
/// Attendees, organizer, status and unrelated properties of `base` survive;
/// exceptions (EXDATEs and overrides) are kept while the series start stays
/// and dropped when it moves or the event stops repeating.
pub fn apply_draft(uid: &str, draft: &CalendarEventDraftV1, base: Option<&Event>) -> Result<Event> {
    if draft.summary.chars().count() > 1_000
        || draft.location.len() > 2_000
        || draft.description.len() > MAX_DRAFT_TEXT
        || draft.reminders.len() > 20
        || draft.url.as_ref().is_some_and(|url| url.len() > 2_000)
    {
        return Err(CalendarError::InvalidInput);
    }
    let kind = draft
        .kind
        .as_deref()
        .map(|name| EventKind::parse(name).ok_or(CalendarError::InvalidInput))
        .transpose()?;
    let guests = draft.attendees.as_deref().map(clean_guests).transpose()?;
    let start = parse_draft_time(&draft.start, draft.all_day, draft.tzid.as_deref())?;
    let end = parse_draft_time(&draft.end, draft.all_day, draft.tzid.as_deref())?;
    if end.to_utc() < start.to_utc() || (draft.all_day && end.local <= start.local) {
        return Err(CalendarError::InvalidInput);
    }
    // The simple form wins over a raw rule.
    let rule_text = match &draft.recurrence {
        Some(recurrence) => Some(crate::recurrence::build(recurrence, &start)?),
        None => draft.rrule.clone(),
    };
    let rrule = rule_text
        .as_ref()
        .map(|rule| rule.trim().to_owned())
        .filter(|rule| !rule.is_empty())
        .map(|rule| {
            let rule = rule.strip_prefix("RRULE:").unwrap_or(&rule).to_owned();
            recur::validate_rule(&rule, &start).map(|()| rule)
        })
        .transpose()?;
    let moved = base.is_some_and(|event| event.start != start);
    let mut event = base.cloned().unwrap_or_else(|| Event {
        uid: uid.to_owned(),
        summary: String::new(),
        description: String::new(),
        location: String::new(),
        start: start.clone(),
        end: end.clone(),
        status: EventStatus::None,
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
    });
    if moved {
        event.exdates.clear();
        event.overrides.clear();
        event.rdates.clear();
    }
    if let Some(kind) = kind {
        event.kind = kind;
    }
    if let Some(guests) = guests {
        let before = std::mem::take(&mut event.attendees);
        event.attendees = guests
            .into_iter()
            .map(|email| {
                before
                    .iter()
                    .find(|person| crate::invite::normalize_address(&person.email) == email)
                    .cloned()
                    .unwrap_or(Person {
                        email,
                        name: None,
                        partstat: PartStat::NeedsAction,
                    })
            })
            .collect();
    }
    event.summary = draft.summary.trim().to_owned();
    event.description = draft.description.clone();
    event.location = draft.location.trim().to_owned();
    event.start = start;
    event.end = end;
    event.rrule = rrule;
    if event.rrule.is_none() && event.rdates.is_empty() {
        // No longer a series: nothing is left for exceptions to refer to.
        event.exdates.clear();
        event.overrides.clear();
    }
    event.url = draft
        .url
        .as_ref()
        .map(|url| url.trim().to_owned())
        .filter(|url| !url.is_empty());
    // The draft lists the reminders before the start. One that the event
    // already has (of any kind, EMAIL included) stays as it is; a new one is a
    // DISPLAY alarm. Alarms the editor does not show (relative to the end)
    // are not touched.
    let before = event.alarms.clone();
    event.alarms = draft
        .reminders
        .iter()
        .map(|minutes| {
            before
                .iter()
                .find(|alarm| !alarm.from_end && alarm.minutes_before == i64::from(*minutes))
                .cloned()
                .unwrap_or(Alarm {
                    minutes_before: i64::from(*minutes),
                    from_end: false,
                    action: "DISPLAY".to_owned(),
                })
        })
        .chain(before.iter().filter(|alarm| alarm.from_end).cloned())
        .collect();
    if base.is_some() {
        event.sequence = event.sequence.saturating_add(1);
    }
    Ok(event)
}

/// Parses an RFC 3339 instant for range queries.
pub fn parse_instant(text: &str) -> Result<Timestamp> {
    text.trim()
        .parse::<Timestamp>()
        .map_err(|_| CalendarError::InvalidInput)
}
