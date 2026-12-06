//! Calendar reminders: when an alarm falls due, what is missed while the app
//! was asleep, and what is already shown. Pure: the caller supplies the clock,
//! the expanded occurrences and the record of reminders already handled, so
//! the desktop scheduler can be driven with a fake clock.
//!
//! Only `DISPLAY` and `AUDIO` alarms make a reminder. A timed event with no
//! such alarm gets the person's default reminder, when one is chosen. A
//! declined event (the account's own attendee status is `DECLINED`) gets none.

use crate::model::{EventTime, PartStat};
use crate::recur::Occurrence;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use url::Url;

/// How far either side of now the reminders are looked at.
pub const HORIZON_HOURS: i64 = 24;
/// A reminder older than this is missed, not shown.
pub const MISSED_AFTER_MINUTES: i64 = 10;
/// Most reminders one plan may show at once; the rest count as missed.
pub const MAX_DUE_PER_PASS: usize = 5;
/// Most reminders one scan returns.
pub const MAX_REMINDERS: usize = 200;
/// Most occurrences one scan expands.
pub const MAX_SCANNED_OCCURRENCES: usize = 2_000;
/// The default reminders a person may choose, in minutes before the start.
pub const DEFAULT_CHOICES: [i64; 4] = [5, 10, 15, 30];

/// One reminder that is due at `trigger`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    /// `calendar|<calendar id>|<uid>|<recurrence id or ->|<trigger>`; one
    /// reminder is shown at most once under this key.
    pub key: String,
    /// Calendar id.
    pub calendar_id: String,
    /// Event UID.
    pub uid: String,
    /// The occurrence as `calendar_events` names it: its recurrence id, or its
    /// start for a single event, formatted like `CalendarOccurrenceV1::start`.
    pub at: String,
    /// SUMMARY, possibly empty.
    pub title: String,
    /// Start of the occurrence.
    pub start: Timestamp,
    /// Whether the occurrence is a whole day.
    pub all_day: bool,
    /// LOCATION, possibly empty.
    pub location: String,
    /// When the reminder is due.
    pub trigger: Timestamp,
    /// The event's Teams, Meet or Zoom join address, `https` only, when it has
    /// one (see [`meeting_url`]).
    pub meeting_url: Option<String>,
}

/// Most bytes of one text (link, location, notes) searched for a meeting link.
const MAX_LINK_SCAN_BYTES: usize = 16 * 1024;
/// Most `https` candidates looked at across the three texts.
const MAX_LINK_CANDIDATES: usize = 16;
/// Longest meeting address kept.
pub const MAX_MEETING_URL_BYTES: usize = 2048;

/// Whether `path` is `prefix` or continues it past a word boundary.
fn path_has_prefix(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix).is_some_and(|rest| {
        rest.chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
    })
}

fn is_meeting_url(url: &Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let path = url.path();
    let zoom = |path: &str| {
        ["/j", "/my", "/wc/join"]
            .iter()
            .any(|prefix| path_has_prefix(path, prefix))
    };
    match host.as_str() {
        "teams.microsoft.com" | "teams.live.com" | "teams.cloud.microsoft" => {
            ["/l/meetup-join", "/meet", "/meetup-join"]
                .iter()
                .any(|prefix| path_has_prefix(path, prefix))
        }
        "meet.google.com" => {
            let slug = path.strip_prefix('/').unwrap_or("");
            slug.bytes()
                .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
                .count()
                >= 3
        }
        "zoom.us" => zoom(path),
        other if other.ends_with(".zoom.us") => zoom(path),
        _ => false,
    }
}

/// The first Teams, Meet or Zoom join address among an event's link, location
/// and notes. Pure and bounded: each text is searched up to
/// [`MAX_LINK_SCAN_BYTES`], at most [`MAX_LINK_CANDIDATES`] addresses are
/// parsed, only `https` without credentials counts, and an address longer than
/// [`MAX_MEETING_URL_BYTES`] is dropped. The address is data from the event and
/// is never logged by callers.
pub fn meeting_url(url: Option<&str>, location: &str, description: &str) -> Option<String> {
    let mut seen = 0_usize;
    for text in [url.unwrap_or(""), location, description] {
        let text = &text[..text.floor_char_boundary(MAX_LINK_SCAN_BYTES)];
        let lower = text.to_ascii_lowercase();
        let mut from = 0;
        while let Some(found) = lower[from..].find("https://") {
            let start = from + found;
            let tail = &text[start..];
            let end = tail
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | ')' | ']')
                })
                .unwrap_or(tail.len());
            from = start + "https://".len();
            seen += 1;
            if seen > MAX_LINK_CANDIDATES {
                return None;
            }
            let raw = tail[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            if raw.len() > MAX_MEETING_URL_BYTES {
                continue;
            }
            if let Ok(parsed) = Url::parse(raw) {
                if is_meeting_url(&parsed) && parsed.as_str().len() <= MAX_MEETING_URL_BYTES {
                    return Some(parsed.into());
                }
            }
        }
    }
    None
}

/// What one pass decided.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Reminders to show now, earliest first; at most [`MAX_DUE_PER_PASS`].
    pub due: Vec<Reminder>,
    /// Reminders that came due since the last pass but are too old to show.
    pub missed: usize,
    /// Keys of every reminder this pass consumed (shown or missed). Record
    /// them so the next pass does not count them again.
    pub handled: Vec<String>,
    /// The next reminder still in the future, if any.
    pub next: Option<Timestamp>,
}

/// Midnight of `date` in the viewer's local zone, as an instant. Falls back to
/// UTC midnight when local midnight does not exist.
pub fn day_start(date: Date) -> Timestamp {
    let midnight = date.to_datetime(Time::MIN);
    crate::tz::viewer_zone()
        .to_ambiguous_timestamp(midnight)
        .compatible()
        .unwrap_or_else(|_| {
            TimeZone::UTC
                .to_ambiguous_timestamp(midnight)
                .compatible()
                .unwrap_or(Timestamp::UNIX_EPOCH)
        })
}

/// The instant an occurrence time denotes. A whole-day value is the viewer's
/// local midnight of that day, so an all-day reminder fires on the local day.
fn anchor(time: &EventTime) -> Timestamp {
    if time.is_date() {
        day_start(time.local.date())
    } else {
        time.to_utc()
    }
}

/// The reminder instants one occurrence produces: one per `DISPLAY` or
/// `AUDIO` alarm, relative to the start or the end. With no such alarm, the
/// default reminder (`default_minutes`) applies to timed occurrences only.
/// Sorted and without repeats.
pub fn occurrence_triggers(
    occurrence: &Occurrence<'_>,
    default_minutes: Option<i64>,
) -> Vec<Timestamp> {
    let mut out: Vec<Timestamp> = occurrence
        .event
        .alarms
        .iter()
        .filter(|alarm| matches!(alarm.action.as_str(), "DISPLAY" | "AUDIO"))
        .filter_map(|alarm| {
            let base = if alarm.from_end {
                anchor(&occurrence.end)
            } else {
                anchor(&occurrence.start)
            };
            // An offset that leaves the range of dates makes no reminder.
            let secs = alarm.minutes_before.checked_mul(60)?;
            base.checked_sub(SignedDuration::from_secs(secs)).ok()
        })
        .collect();
    if out.is_empty() && !occurrence.start.is_date() {
        if let Some(trigger) = default_minutes
            .and_then(|m| m.checked_mul(60))
            .and_then(|secs| {
                anchor(&occurrence.start)
                    .checked_sub(SignedDuration::from_secs(secs))
                    .ok()
            })
        {
            out.push(trigger);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// `true` when the account's own attendee entry (matched by address) declined.
pub fn declined_by(attendees: &[crate::model::Person], account_address: Option<&str>) -> bool {
    let Some(address) = account_address else {
        return false;
    };
    attendees.iter().any(|person| {
        person.partstat == PartStat::Declined && person.email.eq_ignore_ascii_case(address)
    })
}

/// How a toast writes a time of day: the `ui.time-format` app setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeFormat {
    /// The system's own choice; 24-hour unless the caller learns otherwise.
    System,
    /// `2:05 PM`.
    Hour12,
    /// `14:05`.
    Hour24,
}

impl TimeFormat {
    /// The stored setting; a missing or unknown value is [`TimeFormat::System`].
    pub fn from_setting(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("12h") => Self::Hour12,
            Some("24h") => Self::Hour24,
            _ => Self::System,
        }
    }

    /// [`TimeFormat::System`] made definite by what the operating system says
    /// its clock is (`Some(true)` for 24-hour); a chosen format stays as it is.
    pub fn resolve(self, system_24h: Option<bool>) -> Self {
        match (self, system_24h) {
            (Self::System, Some(false)) => Self::Hour12,
            (Self::System, Some(true)) => Self::Hour24,
            (format, _) => format,
        }
    }
}

/// A short start label for a toast: the time on the local day of `now`, else
/// the date and the time (`YYYY-MM-DD 14:05` or `YYYY-MM-DD 2:05 PM`).
pub fn start_label(start: Timestamp, now: Timestamp, format: TimeFormat) -> String {
    start_label_in(start, now, &crate::tz::viewer_zone(), format)
}

/// [`start_label`] in a given zone.
pub fn start_label_in(
    start: Timestamp,
    now: Timestamp,
    tz: &TimeZone,
    format: TimeFormat,
) -> String {
    let local = start.to_zoned(tz.clone());
    let clock = match format {
        TimeFormat::Hour12 => "%-I:%M %p",
        TimeFormat::System | TimeFormat::Hour24 => "%H:%M",
    };
    if local.date() == now.to_zoned(tz.clone()).date() {
        local.strftime(clock).to_string()
    } else {
        local.strftime(&format!("%Y-%m-%d {clock}")).to_string()
    }
}

/// The key of one reminder; see [`Reminder::key`].
pub fn reminder_key(
    calendar_id: &str,
    uid: &str,
    recurrence: Option<&EventTime>,
    trigger: Timestamp,
) -> String {
    let fmt = |ts: Timestamp| {
        ts.to_zoned(TimeZone::UTC)
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
    };
    let recurrence = recurrence.map_or_else(|| "-".to_owned(), |id| fmt(id.to_utc()));
    format!("calendar|{calendar_id}|{uid}|{recurrence}|{}", fmt(trigger))
}

/// Decides one pass at `now`. `since` is when the previous pass ran (the
/// first pass passes `now`): a reminder that came due after `since` but more
/// than [`MISSED_AFTER_MINUTES`] ago is missed, and one that came due before
/// `since` was handled long ago and is ignored. `fired` holds the keys already
/// shown or counted.
pub fn plan(
    now: Timestamp,
    since: Timestamp,
    fired: &HashSet<String>,
    reminders: &[Reminder],
) -> Plan {
    let grace = now - SignedDuration::from_mins(MISSED_AFTER_MINUTES);
    let mut out = Plan::default();
    let mut due: Vec<&Reminder> = Vec::new();
    let mut missed = 0_usize;
    for reminder in reminders {
        if fired.contains(&reminder.key) {
            continue;
        }
        if reminder.trigger > now {
            out.next = Some(
                out.next
                    .map_or(reminder.trigger, |next| next.min(reminder.trigger)),
            );
        } else if reminder.trigger < grace {
            if reminder.trigger > since {
                missed += 1;
                out.handled.push(reminder.key.clone());
            }
        } else {
            due.push(reminder);
        }
    }
    due.sort_by(|a, b| a.trigger.cmp(&b.trigger).then_with(|| a.key.cmp(&b.key)));
    for reminder in due {
        if out.due.len() < MAX_DUE_PER_PASS {
            out.due.push(reminder.clone());
            out.handled.push(reminder.key.clone());
        } else {
            missed += 1;
            out.handled.push(reminder.key.clone());
        }
    }
    out.missed = missed;
    out
}

/// The longest a scheduler sleeps before it looks again, so a wake from sleep
/// or a changed setting is noticed within a minute.
pub const MAX_WAIT_SECONDS: i64 = 60;
/// Most fired keys kept; older ones are dropped first.
pub const MAX_FIRED: usize = 500;
/// The ledger is written when a reminder was handled or this long has passed
/// since the last write, so the "since" mark survives a restart.
pub const SAVE_EVERY_MINUTES: i64 = 5;

#[derive(Serialize, Deserialize, Default)]
struct Wire {
    since: Option<i64>,
    #[serde(default)]
    fired: Vec<(String, i64)>,
}

/// What the scheduler remembers between passes: when the last pass ran and
/// which reminders were already shown or counted. Persisted as a small JSON
/// text so a restart does not show them again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ledger {
    since: Option<Timestamp>,
    fired: Vec<(String, Timestamp)>,
    saved_at: Option<Timestamp>,
}

impl Ledger {
    /// Reads the saved text; anything unreadable starts an empty ledger.
    pub fn load(text: Option<&str>) -> Self {
        let Some(wire) = text.and_then(|text| serde_json::from_str::<Wire>(text).ok()) else {
            return Self::default();
        };
        let at = |secs: i64| Timestamp::from_second(secs).ok();
        let mut fired: Vec<(String, Timestamp)> = wire
            .fired
            .into_iter()
            .filter(|(key, _)| key.len() <= 512)
            .filter_map(|(key, secs)| at(secs).map(|when| (key, when)))
            .collect();
        fired.sort_by_key(|(_, when)| *when);
        let excess = fired.len().saturating_sub(MAX_FIRED);
        fired.drain(..excess);
        Self {
            since: wire.since.and_then(at),
            fired,
            saved_at: None,
        }
    }

    /// The text to save, when a save is due: a reminder was handled, or the
    /// last save is [`SAVE_EVERY_MINUTES`] old. Records the save time.
    pub fn save_if_due(&mut self, now: Timestamp, plan: &Plan) -> Option<String> {
        let stale = self.saved_at.is_none_or(|at| {
            now.duration_since(at) >= SignedDuration::from_mins(SAVE_EVERY_MINUTES)
        });
        if plan.handled.is_empty() && !stale {
            return None;
        }
        self.saved_at = Some(now);
        let wire = Wire {
            since: self.since.map(Timestamp::as_second),
            fired: self
                .fired
                .iter()
                .map(|(key, when)| (key.clone(), when.as_second()))
                .collect(),
        };
        serde_json::to_string(&wire).ok()
    }

    /// Runs one pass at `now` over the reminders found now. Reminders that are
    /// shown or counted are recorded; the pass becomes the new "since" mark.
    /// The mark never reaches back more than [`HORIZON_HOURS`].
    pub fn pass(&mut self, now: Timestamp, reminders: &[Reminder]) -> Plan {
        let horizon = now - SignedDuration::from_hours(HORIZON_HOURS);
        let since = self.since.map_or(now, |at| at.max(horizon));
        let fired: HashSet<String> = self.fired.iter().map(|(key, _)| key.clone()).collect();
        let plan = plan(now, since, &fired, reminders);
        for reminder in plan.due.iter() {
            self.fired.push((reminder.key.clone(), reminder.trigger));
        }
        for key in &plan.handled {
            if !self.fired.iter().any(|(known, _)| known == key) {
                let trigger = reminders
                    .iter()
                    .find(|reminder| &reminder.key == key)
                    .map_or(now, |reminder| reminder.trigger);
                self.fired.push((key.clone(), trigger));
            }
        }
        self.fired
            .retain(|(_, when)| *when >= now - SignedDuration::from_hours(2 * HORIZON_HOURS));
        self.fired.sort_by_key(|(_, when)| *when);
        let excess = self.fired.len().saturating_sub(MAX_FIRED);
        self.fired.drain(..excess);
        self.since = Some(now);
        plan
    }

    /// Keys currently remembered as shown or counted.
    pub fn fired_count(&self) -> usize {
        self.fired.len()
    }

    /// How long a scheduler sleeps after `plan`: until the next reminder, but
    /// never more than [`MAX_WAIT_SECONDS`] and never less than a second.
    pub fn wait_after(plan: &Plan, now: Timestamp) -> std::time::Duration {
        let cap = std::time::Duration::from_secs(MAX_WAIT_SECONDS.unsigned_abs());
        let floor = std::time::Duration::from_secs(1);
        plan.next
            .and_then(|next| std::time::Duration::try_from(next.duration_since(now)).ok())
            .map_or(cap, |until| until.clamp(floor, cap))
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn a_key_names_calendar_event_occurrence_and_trigger() {
        let trigger = Date::constant(2026, 11, 13)
            .at(9, 45, 0, 0)
            .to_zoned(TimeZone::UTC)
            .unwrap()
            .timestamp();
        assert_eq!(
            reminder_key("cal", "uid@x", None, trigger),
            "calendar|cal|uid@x|-|2026-11-13T09:45:00Z"
        );
    }

    #[test]
    fn a_plan_with_nothing_due_names_the_next_trigger() {
        let now = Date::constant(2026, 11, 13)
            .at(9, 0, 0, 0)
            .to_zoned(TimeZone::UTC)
            .unwrap()
            .timestamp();
        let later = now + SignedDuration::from_mins(30);
        let reminder = Reminder {
            key: "k".into(),
            calendar_id: String::new(),
            uid: String::new(),
            at: String::new(),
            title: "Standup".into(),
            start: later,
            all_day: false,
            location: String::new(),
            trigger: later,
            meeting_url: None,
        };
        let result = plan(now, now, &HashSet::new(), std::slice::from_ref(&reminder));
        assert!(result.due.is_empty());
        assert_eq!(result.next, Some(later));
        assert!(result.handled.is_empty());
    }

    #[test]
    fn a_label_is_clock_only_on_the_same_local_day() {
        let now = Timestamp::now();
        let label = start_label(now, now, TimeFormat::Hour24);
        assert_eq!(label.len(), 5);
        assert_eq!(label.as_bytes()[2], b':');
    }

    fn utc(text: &str) -> Timestamp {
        text.parse().expect("a valid timestamp")
    }

    #[test]
    fn labels_follow_each_time_format_morning_and_afternoon() {
        let tz = TimeZone::UTC;
        let now = utc("2026-06-10T07:00:00Z");
        let morning = utc("2026-06-10T09:05:00Z");
        let afternoon = utc("2026-06-10T14:05:00Z");
        let midnight = utc("2026-06-10T00:30:00Z");
        let label = |at, format| start_label_in(at, now, &tz, format);

        assert_eq!(label(morning, TimeFormat::Hour24), "09:05");
        assert_eq!(label(afternoon, TimeFormat::Hour24), "14:05");
        assert_eq!(label(morning, TimeFormat::Hour12), "9:05 AM");
        assert_eq!(label(afternoon, TimeFormat::Hour12), "2:05 PM");
        assert_eq!(label(midnight, TimeFormat::Hour12), "12:30 AM");
        // System without word from the OS keeps the 24-hour clock.
        assert_eq!(label(morning, TimeFormat::System), "09:05");
        assert_eq!(label(afternoon, TimeFormat::System), "14:05");
    }

    #[test]
    fn another_day_carries_the_date_in_each_format() {
        let tz = TimeZone::UTC;
        let now = utc("2026-06-10T07:00:00Z");
        let tomorrow = utc("2026-06-11T14:05:00Z");
        let earlier = utc("2026-06-09T09:05:00Z");
        assert_eq!(
            start_label_in(tomorrow, now, &tz, TimeFormat::Hour24),
            "2026-06-11 14:05"
        );
        assert_eq!(
            start_label_in(tomorrow, now, &tz, TimeFormat::Hour12),
            "2026-06-11 2:05 PM"
        );
        assert_eq!(
            start_label_in(earlier, now, &tz, TimeFormat::Hour12),
            "2026-06-09 9:05 AM"
        );
        assert_eq!(
            start_label_in(earlier, now, &tz, TimeFormat::System),
            "2026-06-09 09:05"
        );
    }

    #[test]
    fn the_day_is_the_viewer_zone_day() {
        let tz = TimeZone::get("Asia/Tokyo").expect("bundled zone");
        // 23:30 UTC on the 10th is already 08:30 on the 11th in Tokyo.
        let now = utc("2026-06-10T23:00:00Z");
        let start = utc("2026-06-10T23:30:00Z");
        assert_eq!(
            start_label_in(start, now, &tz, TimeFormat::Hour12),
            "8:30 AM"
        );
    }

    #[test]
    fn the_setting_value_maps_to_a_format_and_unknown_is_system() {
        assert_eq!(TimeFormat::from_setting(Some("12h")), TimeFormat::Hour12);
        assert_eq!(TimeFormat::from_setting(Some("24h")), TimeFormat::Hour24);
        assert_eq!(TimeFormat::from_setting(Some(" 24h ")), TimeFormat::Hour24);
        assert_eq!(TimeFormat::from_setting(Some("system")), TimeFormat::System);
        for refused in ["", "12", "24H", "13h", "hour12", "12h; drop"] {
            assert_eq!(
                TimeFormat::from_setting(Some(refused)),
                TimeFormat::System,
                "{refused:?}"
            );
        }
        assert_eq!(TimeFormat::from_setting(None), TimeFormat::System);
    }

    #[test]
    fn system_is_resolved_by_the_operating_system_clock() {
        assert_eq!(TimeFormat::System.resolve(Some(false)), TimeFormat::Hour12);
        assert_eq!(TimeFormat::System.resolve(Some(true)), TimeFormat::Hour24);
        assert_eq!(TimeFormat::System.resolve(None), TimeFormat::System);
        // A chosen format is never overridden by the system.
        assert_eq!(TimeFormat::Hour24.resolve(Some(false)), TimeFormat::Hour24);
        assert_eq!(TimeFormat::Hour12.resolve(Some(true)), TimeFormat::Hour12);
    }
}
