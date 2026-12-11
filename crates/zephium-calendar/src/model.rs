//! Safe, owned iCalendar model. Everything here is plain data.

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{Disambiguation, TimeZone};
use jiff::{SignedDuration, Timestamp};

/// How an iCalendar time is anchored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TimeKind {
    /// A whole day (`VALUE=DATE`).
    Date,
    /// An absolute instant (`...Z`).
    Utc,
    /// Wall-clock time in an IANA zone (`TZID=`).
    Zoned(TimeZone),
    /// Wall-clock time without a zone; read as the viewer's local time.
    Floating,
}

/// One start, end, RDATE, EXDATE or RECURRENCE-ID value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventTime {
    /// How `local` is anchored.
    pub kind: TimeKind,
    /// Wall-clock value. For [`TimeKind::Date`] the time is midnight; for
    /// [`TimeKind::Utc`] it is the UTC value.
    pub local: DateTime,
}

impl EventTime {
    /// A whole-day value.
    pub fn date(date: Date) -> Self {
        Self {
            kind: TimeKind::Date,
            local: date.to_datetime(Time::MIN),
        }
    }

    /// An absolute instant.
    pub fn utc(instant: Timestamp) -> Self {
        Self {
            kind: TimeKind::Utc,
            local: instant.to_zoned(TimeZone::UTC).datetime(),
        }
    }

    /// `true` for whole-day values.
    pub fn is_date(&self) -> bool {
        self.kind == TimeKind::Date
    }

    /// The instant this value denotes. A floating time is the viewer's
    /// local wall-clock time (the machine's zone); a whole day is read as UTC
    /// midnight so days sort consistently. A wall-clock time skipped by a DST
    /// jump moves forward by the gap.
    pub fn to_utc(&self) -> Timestamp {
        match &self.kind {
            TimeKind::Zoned(tz) => resolve_local(tz, self.local),
            TimeKind::Floating => resolve_floating(self.local),
            _ => TimeZone::UTC
                .to_ambiguous_timestamp(self.local)
                .compatible()
                .unwrap_or(Timestamp::UNIX_EPOCH),
        }
    }

    /// The same anchoring, shifted by an absolute duration.
    pub fn plus(&self, delta: SignedDuration) -> Self {
        match &self.kind {
            TimeKind::Zoned(tz) => {
                let shifted = self.to_utc().checked_add(delta).unwrap_or(self.to_utc());
                Self {
                    kind: self.kind.clone(),
                    local: shifted.to_zoned(tz.clone()).datetime(),
                }
            }
            _ => Self {
                kind: self.kind.clone(),
                local: self.local.checked_add(delta).unwrap_or(self.local),
            },
        }
    }

    /// Absolute duration from `earlier` to `self`.
    pub fn since(&self, earlier: &Self) -> SignedDuration {
        self.to_utc().duration_since(earlier.to_utc())
    }
}

/// Maps a wall-clock value to an instant: a time skipped by a DST jump moves
/// forward by the gap, a repeated one takes its first occurrence.
pub fn resolve_local(tz: &TimeZone, local: DateTime) -> Timestamp {
    resolve_with(tz, local)
}

fn resolve_with(zone: &TimeZone, local: DateTime) -> Timestamp {
    zone.to_ambiguous_timestamp(local)
        .disambiguate(Disambiguation::Compatible)
        .unwrap_or_else(|_| {
            TimeZone::UTC
                .to_ambiguous_timestamp(local)
                .compatible()
                .unwrap_or(Timestamp::UNIX_EPOCH)
        })
}

#[cfg(test)]
thread_local! {
    static FLOATING_ZONE: std::cell::RefCell<Option<TimeZone>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with floating times read in `zone` instead of the machine's zone
/// (this thread only), so tests do not depend on the host.
#[cfg(test)]
pub(crate) fn with_floating_zone<R>(zone: TimeZone, f: impl FnOnce() -> R) -> R {
    let before = FLOATING_ZONE.with(|cell| cell.borrow_mut().replace(zone));
    let result = f();
    FLOATING_ZONE.with(|cell| *cell.borrow_mut() = before);
    result
}

/// A floating wall-clock time as an instant, in the viewer's zone (the chosen one,
/// else the machine's).
fn resolve_floating(local: DateTime) -> Timestamp {
    #[cfg(test)]
    if let Some(zone) = FLOATING_ZONE.with(|cell| cell.borrow().clone()) {
        return resolve_local(&zone, local);
    }
    resolve_with(&crate::tz::viewer_zone(), local)
}

/// STATUS of an event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventStatus {
    /// No STATUS or an unknown one.
    None,
    /// `CONFIRMED`.
    Confirmed,
    /// `TENTATIVE`.
    Tentative,
    /// `CANCELLED`.
    Cancelled,
}

impl EventStatus {
    /// Wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Confirmed => "confirmed",
            Self::Tentative => "tentative",
            Self::Cancelled => "cancelled",
        }
    }
}

/// What kind of time an event blocks (T-721).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EventKind {
    /// An ordinary event.
    #[default]
    Default,
    /// Away: Google `outOfOffice`, Microsoft `showAs: oof`,
    /// `X-MICROSOFT-CDO-BUSYSTATUS:OOF` in iCalendar.
    OutOfOffice,
    /// Time kept for focused work: Google `focusTime`.
    FocusTime,
}

impl EventKind {
    /// Wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::OutOfOffice => "out_of_office",
            Self::FocusTime => "focus_time",
        }
    }

    /// The kind for a wire name; `None` for an unknown one.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "default" => Some(Self::Default),
            "out_of_office" => Some(Self::OutOfOffice),
            "focus_time" => Some(Self::FocusTime),
            _ => None,
        }
    }
}

/// PARTSTAT of an attendee.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PartStat {
    /// `NEEDS-ACTION` (the default).
    NeedsAction,
    /// `ACCEPTED`.
    Accepted,
    /// `DECLINED`.
    Declined,
    /// `TENTATIVE`.
    Tentative,
    /// `DELEGATED`.
    Delegated,
}

impl PartStat {
    /// Wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeedsAction => "needs_action",
            Self::Accepted => "accepted",
            Self::Declined => "declined",
            Self::Tentative => "tentative",
            Self::Delegated => "delegated",
        }
    }
}

/// An organizer or attendee.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Person {
    /// Address without the `mailto:` prefix.
    pub email: String,
    /// `CN` parameter.
    pub name: Option<String>,
    /// Participation status (attendees only).
    pub partstat: PartStat,
}

/// A VALARM with a trigger relative to the event.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Alarm {
    /// Minutes before the start; negative means after.
    pub minutes_before: i64,
    /// `true` when relative to the end instead of the start.
    pub from_end: bool,
    /// ACTION (`DISPLAY`, `AUDIO`, `EMAIL`), upper-case.
    pub action: String,
}

/// A parsed VEVENT with its exceptions.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// UID.
    pub uid: String,
    /// SUMMARY.
    pub summary: String,
    /// DESCRIPTION.
    pub description: String,
    /// LOCATION.
    pub location: String,
    /// DTSTART.
    pub start: EventTime,
    /// DTEND or DTSTART + DURATION; defaults per RFC 5545.
    pub end: EventTime,
    /// STATUS.
    pub status: EventStatus,
    /// Out of office or focus time (T-721).
    pub kind: EventKind,
    /// ORGANIZER.
    pub organizer: Option<Person>,
    /// ATTENDEE list.
    pub attendees: Vec<Person>,
    /// VALARMs.
    pub alarms: Vec<Alarm>,
    /// URL.
    pub url: Option<String>,
    /// SEQUENCE.
    pub sequence: u32,
    /// RRULE value (validated), without the `RRULE:` prefix.
    pub rrule: Option<String>,
    /// RDATE values.
    pub rdates: Vec<EventTime>,
    /// EXDATE values.
    pub exdates: Vec<EventTime>,
    /// RECURRENCE-ID when this is an override of one occurrence.
    pub recurrence_id: Option<EventTime>,
    /// Overrides of single occurrences (masters only).
    pub overrides: Vec<Event>,
}

impl Event {
    /// `true` when the event repeats.
    pub fn is_recurring(&self) -> bool {
        self.rrule.is_some() || !self.rdates.is_empty()
    }
}
