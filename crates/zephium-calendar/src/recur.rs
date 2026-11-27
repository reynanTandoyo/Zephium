//! Bounded occurrence expansion for one event: RRULE, RDATE, EXDATE and
//! RECURRENCE-ID overrides.

use crate::error::{CalendarError, Result};
use crate::model::{Event, EventStatus, EventTime, TimeKind};
use chrono::{
    DateTime, Datelike, Duration, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc,
};
use rrule::{RRuleSet, Tz};
use std::str::FromStr;

/// Most occurrences produced for one event in one query.
pub const MAX_OCCURRENCES_PER_EVENT: usize = 1_000;

/// Most generated instances walked for a single event before stopping and
/// marking the expansion truncated (about 130 years of a daily rule).
pub const MAX_WALKED_PER_EVENT: usize = 50_000;

/// Most generated instances walked across all events of a single calendar
/// query.
pub const MAX_WALKED_PER_QUERY: usize = 250_000;

/// One concrete instance of an event.
#[derive(Clone, Debug, PartialEq)]
pub struct Occurrence<'a> {
    /// Event that supplies the text: the master, or the override.
    pub event: &'a Event,
    /// Start of this instance.
    pub start: EventTime,
    /// End of this instance.
    pub end: EventTime,
    /// Original start of this instance in the series (RECURRENCE-ID), when
    /// the event repeats or is an override.
    pub instance: Option<EventTime>,
}

/// Instances found for one event.
#[derive(Debug, Default)]
pub struct Expansion<'a> {
    /// Instances overlapping the range, unsorted.
    pub occurrences: Vec<Occurrence<'a>>,
    /// `true` when a limit cut the result short.
    pub truncated: bool,
}

fn overlaps(start: &EventTime, end: &EventTime, from: DateTime<Utc>, to: DateTime<Utc>) -> bool {
    let (s, e) = (start.to_utc(), end.to_utc());
    if e <= s {
        s >= from && s < to
    } else {
        s < to && e > from
    }
}

fn same_instance(a: &EventTime, b: &EventTime) -> bool {
    if a.is_date() || b.is_date() {
        a.local.date() == b.local.date()
    } else {
        a.to_utc() == b.to_utc()
    }
}

/// Rewrites UNTIL into a UTC instant, the one form the generator accepts for
/// every kind of DTSTART.
fn normalize_rule(rule: &str, start: &EventTime) -> Option<String> {
    let mut parts = Vec::new();
    for part in rule.split(';') {
        let (key, value) = part.split_once('=')?;
        let key = key.trim().to_ascii_uppercase();
        if key == "UNTIL" {
            let value = value.trim();
            let instant = if let Some(stripped) = value.strip_suffix(['Z', 'z']) {
                NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S")
                    .ok()?
                    .and_utc()
            } else if value.len() == 8 {
                let day_end = NaiveDate::parse_from_str(value, "%Y%m%d")
                    .ok()?
                    .and_time(NaiveTime::from_hms_opt(23, 59, 59)?);
                resolve_in(start, day_end)
            } else {
                let local = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S").ok()?;
                resolve_in(start, local)
            };
            parts.push(format!("UNTIL={}", instant.format("%Y%m%dT%H%M%SZ")));
        } else {
            parts.push(format!("{key}={}", value.trim()));
        }
    }
    Some(parts.join(";"))
}

fn resolve_in(start: &EventTime, local: NaiveDateTime) -> DateTime<Utc> {
    match &start.kind {
        TimeKind::Zoned(tz) => crate::model::resolve_local(*tz, local),
        _ => local.and_utc(),
    }
}

/// Checks that `rule` is a usable RRULE for an event starting at `start`.
pub fn validate_rule(rule: &str, start: &EventTime) -> Result<()> {
    build_set(rule, start).map(drop)
}

/// Most `BYMINUTE` values a rule may name.
const MAX_BYMINUTE_VALUES: usize = 4;

/// `true` for a rule that repeats more often than a few times an hour.
/// Reaching a window walks every instance since DTSTART, so such a rule from
/// a feed, a server or an invitation would hold the calendar for a long time
/// on every query. `rule` is the output of [`normalize_rule`] (keys in
/// capitals).
fn too_frequent(rule: &str) -> bool {
    rule.split(';')
        .filter_map(|part| part.split_once('='))
        .any(|(key, value)| match key {
            "FREQ" => matches!(value.to_ascii_uppercase().as_str(), "SECONDLY" | "MINUTELY"),
            "BYSECOND" => value.split(',').count() > 1,
            "BYMINUTE" => value.split(',').count() > MAX_BYMINUTE_VALUES,
            _ => false,
        })
}

fn build_set(rule: &str, start: &EventTime) -> Result<RRuleSet> {
    let rule = normalize_rule(rule, start).ok_or(CalendarError::InvalidInput)?;
    if too_frequent(&rule) {
        return Err(CalendarError::InvalidInput);
    }
    let dtstart = match &start.kind {
        TimeKind::Zoned(tz) => format!(
            "DTSTART;TZID={}:{}",
            tz.name(),
            start.local.format("%Y%m%dT%H%M%S")
        ),
        _ => format!("DTSTART:{}Z", start.local.format("%Y%m%dT%H%M%S")),
    };
    RRuleSet::from_str(&format!("{dtstart}\nRRULE:{rule}")).map_err(|_| CalendarError::InvalidInput)
}

fn instance_from(start: &EventTime, generated: &DateTime<Tz>) -> EventTime {
    match &start.kind {
        TimeKind::Zoned(tz) => EventTime {
            kind: TimeKind::Zoned(*tz),
            local: generated.naive_local(),
        },
        TimeKind::Date => EventTime::date(generated.date_naive()),
        kind => EventTime {
            kind: kind.clone(),
            local: generated.naive_utc(),
        },
    }
}

enum Skip {
    Ended,
    To(Box<RRuleSet>),
}

enum SkipUnit {
    Hours(i64),
    Days(i64),
    Months(i64),
}

/// Rewrites `DTSTART` (and `COUNT`) arithmetically before building the
/// generator, only for rules whose result is provably the same: parts limited
/// to `FREQ`, `INTERVAL`, `COUNT`, `UNTIL`, `WKST`; `FREQ` `DAILY` or `WEEKLY`
/// (any start kind), `HOURLY` (`Utc` or `Floating` start only), `MONTHLY`
/// (start day 28 or lower), `YEARLY` (start not on 29 February). Such rules
/// make exactly one instance per period, so skipping `k` periods means
/// `COUNT` minus `k` (the only known exception is a whole local day removed
/// from a zone, such as `Pacific/Apia` 2011-12-30, which can move the end of
/// a `COUNT` series by one). Keeps two periods of margin before `after`,
/// requires that a zoned `DTSTART` and the shifted one are unambiguous local
/// times, and returns `None` whenever anything does not fit.
fn skip_ahead(rule: &str, start: &EventTime, after: DateTime<Utc>) -> Option<Skip> {
    let rule = normalize_rule(rule, start)?;
    let mut pairs = Vec::new();
    for part in rule.split(';') {
        if part.is_empty() {
            continue;
        }
        pairs.push(part.split_once('=')?);
    }

    let mut freq: Option<&str> = None;
    let mut interval: i64 = 1;
    let mut count: Option<u64> = None;
    let mut until: Option<DateTime<Utc>> = None;
    let mut byday: Option<&str> = None;

    for &(key, value) in &pairs {
        match key {
            "FREQ" => freq = Some(value),
            "INTERVAL" => {
                let parsed = value.parse::<u32>().ok()?;
                if parsed == 0 {
                    return None;
                }
                interval = i64::from(parsed);
            }
            "COUNT" => {
                count = Some(value.parse::<u64>().ok()?);
            }
            "UNTIL" => {
                let raw = value.strip_suffix('Z')?;
                until = Some(
                    NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%S")
                        .ok()?
                        .and_utc(),
                );
            }
            "BYDAY" => byday = Some(value),
            "WKST" => {}
            _ => return None,
        }
    }

    let freq_upper = freq?.to_ascii_uppercase();
    if let Some(raw_byday) = byday {
        if freq_upper != "WEEKLY" {
            return None;
        }
        let mut codes = Vec::new();
        for item in raw_byday.split(',') {
            let code = item.trim().to_ascii_uppercase();
            if !matches!(
                code.as_str(),
                "MO" | "TU" | "WE" | "TH" | "FR" | "SA" | "SU"
            ) {
                return None;
            }
            codes.push(code);
        }
        if codes.is_empty() {
            return None;
        }
        if count.is_some() {
            let start_code = match start.local.weekday() {
                chrono::Weekday::Mon => "MO",
                chrono::Weekday::Tue => "TU",
                chrono::Weekday::Wed => "WE",
                chrono::Weekday::Thu => "TH",
                chrono::Weekday::Fri => "FR",
                chrono::Weekday::Sat => "SA",
                chrono::Weekday::Sun => "SU",
            };
            if codes.len() != 1 || codes[0] != start_code {
                return None;
            }
        }
    }

    let unit = match freq_upper.as_str() {
        "DAILY" => SkipUnit::Days(1),
        "WEEKLY" => SkipUnit::Days(7),
        "HOURLY" if matches!(start.kind, TimeKind::Utc | TimeKind::Floating) => SkipUnit::Hours(1),
        "MONTHLY" if start.local.day() <= 28 => SkipUnit::Months(1),
        "YEARLY" if !(start.local.month() == 2 && start.local.day() == 29) => SkipUnit::Months(12),
        _ => return None,
    };

    if let TimeKind::Zoned(tz) = &start.kind {
        tz.from_local_datetime(&start.local).single()?;
    }

    let after_local = match &start.kind {
        TimeKind::Zoned(tz) => after.with_timezone(tz).naive_local(),
        _ => after.naive_utc(),
    };

    let n = match unit {
        SkipUnit::Hours(h) => {
            let step_seconds = h.checked_mul(3_600)?.checked_mul(interval)?;
            (after_local - start.local).num_seconds() / step_seconds
        }
        SkipUnit::Days(d) => {
            let step_seconds = d.checked_mul(86_400)?.checked_mul(interval)?;
            (after_local - start.local).num_seconds() / step_seconds
        }
        SkipUnit::Months(m) => {
            let start_months = i64::from(start.local.year())
                .checked_mul(12)?
                .checked_add(i64::from(start.local.month0()))?;
            let after_months = i64::from(after_local.year())
                .checked_mul(12)?
                .checked_add(i64::from(after_local.month0()))?;
            let step_months = m.checked_mul(interval)?;
            (after_months.checked_sub(start_months)?) / step_months
        }
    };
    if n < 3 {
        return None;
    }

    let mut k = n.checked_sub(2)?;
    let mut shifted: Option<(i64, NaiveDateTime)> = None;
    for _ in 0..3 {
        if k <= 0 {
            return None;
        }
        let new_local = match unit {
            SkipUnit::Hours(h) => {
                let hours = k.checked_mul(interval)?.checked_mul(h)?;
                start
                    .local
                    .checked_add_signed(Duration::try_hours(hours)?)?
            }
            SkipUnit::Days(d) => {
                let days = k.checked_mul(interval)?.checked_mul(d)?;
                start.local.checked_add_signed(Duration::try_days(days)?)?
            }
            SkipUnit::Months(m) => {
                let months = u32::try_from(k.checked_mul(interval)?.checked_mul(m)?).ok()?;
                start.local.checked_add_months(Months::new(months))?
            }
        };
        if let TimeKind::Zoned(tz) = &start.kind {
            if tz.from_local_datetime(&new_local).single().is_none() {
                k -= 1;
                continue;
            }
        }
        shifted = Some((k, new_local));
        break;
    }
    let (k, new_local) = shifted?;
    let new_start = EventTime {
        kind: start.kind.clone(),
        local: new_local,
    };

    let k_u64 = u64::try_from(k).ok()?;
    let new_count = match count {
        Some(c) if c <= k_u64 => return Some(Skip::Ended),
        Some(c) => Some(c - k_u64),
        None => None,
    };
    if let Some(until_instant) = until {
        if until_instant < new_start.to_utc() {
            return Some(Skip::Ended);
        }
    }

    let rebuilt = pairs
        .into_iter()
        .map(|(key, value)| {
            if key == "COUNT" {
                if let Some(c) = new_count {
                    return format!("COUNT={c}");
                }
            }
            format!("{key}={value}")
        })
        .collect::<Vec<_>>()
        .join(";");
    build_set(&rebuilt, &new_start)
        .ok()
        .map(|s| Skip::To(Box::new(s)))
}

/// Expands `event` for `[from, to)`, producing at most `max` instances.
pub fn expand(event: &Event, from: DateTime<Utc>, to: DateTime<Utc>, max: usize) -> Expansion<'_> {
    let mut walk = MAX_WALKED_PER_EVENT;
    expand_within(event, from, to, max, &mut walk)
}

/// Expands `event` for `[from, to)`, producing at most `max` instances and
/// spending from the shared `walk` budget (decreased by the number of
/// instances generated). `rrule`'s own empty-period guard (`limit()`) stays
/// on; when it ends the walk no truncation flag is available because the
/// crate keeps that flag private.
pub fn expand_within<'a>(
    event: &'a Event,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    max: usize,
    walk: &mut usize,
) -> Expansion<'a> {
    let mut out = Expansion::default();
    let max = max.min(MAX_OCCURRENCES_PER_EVENT);
    if to <= from || event.status == EventStatus::Cancelled {
        return out;
    }
    let delta = if event.start.is_date() || matches!(event.start.kind, TimeKind::Floating) {
        event.end.local - event.start.local
    } else {
        event.end.since(&event.start)
    };

    if !event.is_recurring() {
        if overlaps(&event.start, &event.end, from, to) {
            out.occurrences.push(Occurrence {
                event,
                start: event.start.clone(),
                end: event.end.clone(),
                instance: None,
            });
        }
        return out;
    }

    let mut instances: Vec<EventTime> = Vec::new();
    if let Some(rule) = &event.rrule {
        if let Ok(set) = build_set(rule, &event.start) {
            let after = from - delta - Duration::days(1);
            // Floating instances are generated as if UTC; the local zone can
            // be a day away from it, and `overlaps` decides below.
            let before = if matches!(event.start.kind, TimeKind::Floating) {
                to + Duration::days(1)
            } else {
                to
            };
            let set = match skip_ahead(rule, &event.start, after) {
                Some(Skip::Ended) => None,
                Some(Skip::To(skipped)) => Some(*skipped),
                None => Some(set),
            };
            if let Some(set) = set {
                let set = set.limit();
                let budget = (*walk).min(MAX_WALKED_PER_EVENT);
                let (low, high) = (
                    after.with_timezone(&Tz::UTC),
                    before.with_timezone(&Tz::UTC),
                );
                let mut walked = 0_usize;
                let mut found = Vec::new();
                for generated in &set {
                    walked += 1;
                    if walked > budget {
                        out.truncated = true;
                        break;
                    }
                    if generated < low {
                        continue;
                    }
                    if generated > high {
                        break;
                    }
                    if found.len() > max {
                        out.truncated = true;
                        break;
                    }
                    found.push(generated);
                }
                *walk = walk.saturating_sub(walked.min(budget));
                instances.extend(
                    found
                        .iter()
                        .map(|generated| instance_from(&event.start, generated)),
                );
            }
        } else {
            // An unusable rule degrades to the first instance only.
            instances.push(event.start.clone());
        }
    } else {
        instances.push(event.start.clone());
    }
    instances.extend(event.rdates.iter().cloned());

    let overridden = |instance: &EventTime| -> bool {
        event.overrides.iter().any(|item| {
            item.recurrence_id
                .as_ref()
                .is_some_and(|id| same_instance(id, instance))
        })
    };
    let mut seen: Vec<EventTime> = Vec::new();
    for instance in instances {
        if event
            .exdates
            .iter()
            .any(|excluded| same_instance(excluded, &instance))
            || overridden(&instance)
            || seen.iter().any(|known| same_instance(known, &instance))
        {
            continue;
        }
        let end = instance.plus(delta);
        if !overlaps(&instance, &end, from, to) {
            continue;
        }
        if out.occurrences.len() >= max {
            out.truncated = true;
            break;
        }
        seen.push(instance.clone());
        out.occurrences.push(Occurrence {
            event,
            instance: Some(instance.clone()),
            start: instance,
            end,
        });
    }

    // Overrides live at their own time, which may differ from the instance
    // they replace.
    for item in &event.overrides {
        if item.status == EventStatus::Cancelled {
            continue;
        }
        if overlaps(&item.start, &item.end, from, to) {
            if out.occurrences.len() >= max {
                out.truncated = true;
                break;
            }
            out.occurrences.push(Occurrence {
                event: item,
                start: item.start.clone(),
                end: item.end.clone(),
                instance: item.recurrence_id.clone(),
            });
        }
    }
    out
}

/// `true` when `instance` is one of the generated instances of `master`
/// (ignoring its EXDATEs and overrides): the RECURRENCE-ID of an occurrence
/// that can be edited or deleted on its own.
pub fn is_instance(master: &Event, instance: &EventTime) -> bool {
    if !master.is_recurring() {
        return false;
    }
    let mut probe = master.clone();
    probe.overrides.clear();
    probe.exdates.clear();
    let from = instance.to_utc();
    let found = expand(
        &probe,
        from,
        from + Duration::seconds(1),
        MAX_OCCURRENCES_PER_EVENT,
    )
    .occurrences
    .iter()
    .any(|occurrence| {
        occurrence
            .instance
            .as_ref()
            .is_some_and(|known| same_instance(known, instance))
    });
    found
}

/// `true` when two times denote the same instance of a series.
pub fn same_time(a: &EventTime, b: &EventTime) -> bool {
    same_instance(a, b)
}

/// End of the instance of `master` that starts at `instance`.
pub fn instance_end(master: &Event, instance: &EventTime) -> EventTime {
    let delta = if master.start.is_date() || matches!(master.start.kind, TimeKind::Floating) {
        master.end.local - master.start.local
    } else {
        master.end.since(&master.start)
    };
    instance.plus(delta)
}

/// Midnight-UTC helper for tests and callers that hold a date.
pub fn utc_midnight(date: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&date.and_time(NaiveTime::MIN))
}
