//! VTIMEZONE components for the zones an event uses, generated from the IANA
//! database, so servers and clients that do not know a `TZID` (Outlook,
//! Exchange, older CalDAV servers) still place the event correctly.
//!
//! The observances are derived from the transitions of one reference year.
//! A zone with exactly one daylight-saving pair gets the usual yearly rule
//! (`FREQ=YEARLY;BYMONTH=..;BYDAY=..`); any other zone gets a fixed offset
//! (no transitions) or one dated observance per transition.

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

const MIN_YEAR: i32 = 1970;
const MAX_YEAR: i32 = 2100;

#[derive(Clone, Debug)]
struct Transition {
    /// Wall-clock time just before the change.
    local: DateTime,
    from: i32,
    to: i32,
    daylight: bool,
    abbreviation: String,
}

fn offset_seconds(zone: &TimeZone, at: Timestamp) -> i32 {
    zone.to_offset(at).seconds()
}

fn describe(zone: &TimeZone, at: Timestamp) -> (bool, String) {
    let info = zone.to_offset_info(at);
    (info.dst().is_dst(), info.abbreviation().to_owned())
}

fn transitions_in(zone: &TimeZone, year: i32) -> Vec<Transition> {
    let Ok(first) = Date::new(year as i16, 1, 1) else {
        return Vec::new();
    };
    let start = TimeZone::UTC
        .to_ambiguous_timestamp(first.at(0, 0, 0, 0))
        .compatible()
        .unwrap_or(Timestamp::UNIX_EPOCH);
    let end = Date::new((year + 1) as i16, 1, 1)
        .ok()
        .and_then(|d| {
            TimeZone::UTC
                .to_ambiguous_timestamp(d.at(0, 0, 0, 0))
                .compatible()
                .ok()
        })
        .unwrap_or(start);
    let mut out = Vec::new();
    for tr in zone.following(start) {
        let at = tr.timestamp();
        if at >= end {
            break;
        }
        let before = offset_seconds(zone, at - SignedDuration::from_secs(1));
        let after = tr.offset().seconds();
        if before != after {
            let (daylight, abbreviation) = describe(zone, at);
            let local = (at + SignedDuration::from_secs(i64::from(before)))
                .to_zoned(TimeZone::UTC)
                .datetime();
            out.push(Transition {
                local,
                from: before,
                to: after,
                daylight,
                abbreviation,
            });
        }
    }
    out
}

fn format_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let seconds = seconds.abs();
    format!("{sign}{:02}{:02}", seconds / 3600, (seconds % 3600) / 60)
}

fn yearly_rule(local: DateTime) -> String {
    let date = local.date();
    let weekday =
        ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][date.weekday().to_monday_zero_offset() as usize];
    let nth = if date.day() + 7 > date.days_in_month() {
        -1
    } else {
        i64::from((date.day() - 1) / 7 + 1)
    };
    format!("FREQ=YEARLY;BYMONTH={};BYDAY={nth}{weekday}", date.month())
}

fn observance(out: &mut Vec<String>, transition: &Transition, rule: bool) {
    let kind = if transition.daylight {
        "DAYLIGHT"
    } else {
        "STANDARD"
    };
    out.push(format!("BEGIN:{kind}"));
    out.push(format!(
        "DTSTART:{}",
        transition.local.strftime("%Y%m%dT%H%M%S")
    ));
    out.push(format!("TZOFFSETFROM:{}", format_offset(transition.from)));
    out.push(format!("TZOFFSETTO:{}", format_offset(transition.to)));
    if !transition.abbreviation.is_empty() {
        out.push(format!("TZNAME:{}", transition.abbreviation));
    }
    if rule {
        out.push(format!("RRULE:{}", yearly_rule(transition.local)));
    }
    out.push(format!("END:{kind}"));
}

/// Most years a VTIMEZONE reaches back from the last year in use.
const MAX_SPAN_YEARS: i32 = 30;

fn same_pattern(a: &[Transition], b: &[Transition]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.daylight == y.daylight
                && x.from == y.from
                && x.to == y.to
                && x.local.time() == y.local.time()
                && yearly_rule(x.local) == yearly_rule(y.local)
        })
}

/// The lines (unfolded, without line ends) of the VTIMEZONE for `zone`,
/// anchored at `year` (clamped to 1970-2100).
pub fn component(zone: &TimeZone, year: i32) -> Vec<String> {
    component_span(zone, year, year)
}

/// The VTIMEZONE for a zone used from `first` to `last` (the later of the
/// last year in use and the present; each clamped to 1970-2100, at most 30
/// years apart). The rule of `last` becomes a yearly rule that starts in the
/// earliest year it has held without change, so later instances keep the
/// current rule; years before that, back to `first`, get one dated observance
/// per transition, so a series that began before a rule change is placed
/// correctly too.
pub fn component_span(zone: &TimeZone, first: i32, last: i32) -> Vec<String> {
    let last = last.clamp(MIN_YEAR, MAX_YEAR);
    let first = first.clamp(MIN_YEAR, last).max(last - MAX_SPAN_YEARS);
    let mut out = vec![
        "BEGIN:VTIMEZONE".to_owned(),
        format!("TZID:{}", zone.iana_name().unwrap_or("UTC")),
    ];
    let current = transitions_in(zone, last);
    match current.as_slice() {
        [a, b] if a.daylight != b.daylight => {
            let mut stable = last;
            while stable > first && same_pattern(&transitions_in(zone, stable - 1), &current) {
                stable -= 1;
            }
            for year in first..stable {
                for transition in transitions_in(zone, year) {
                    observance(&mut out, &transition, false);
                }
            }
            let anchored = transitions_in(zone, stable);
            if let [a, b] = anchored.as_slice() {
                observance(&mut out, a, true);
                observance(&mut out, b, true);
            }
        }
        _ => {
            let start = Date::new(first as i16, 1, 1)
                .map(|d| d.at(0, 0, 0, 0))
                .unwrap_or_default();
            let at = TimeZone::UTC
                .to_ambiguous_timestamp(start)
                .compatible()
                .unwrap_or(Timestamp::UNIX_EPOCH);
            let offset = offset_seconds(zone, at);
            let (daylight, abbreviation) = describe(zone, at);
            // The offset in force when the span begins; changes follow dated.
            let dated: Vec<Transition> = (first..=last)
                .flat_map(|year| transitions_in(zone, year))
                .collect();
            if dated.is_empty() || current.is_empty() {
                observance(
                    &mut out,
                    &Transition {
                        local: start,
                        from: offset,
                        to: offset,
                        daylight,
                        abbreviation,
                    },
                    false,
                );
            }
            for transition in &dated {
                observance(&mut out, transition, false);
            }
        }
    }
    out.push("END:VTIMEZONE".to_owned());
    out
}
