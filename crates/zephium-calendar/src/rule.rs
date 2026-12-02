//! Own RRULE generator (RFC 5545 section 3.3.10), used by [`crate::recur`].
//!
//! Replaces the `rrule` crate, which pulled the unmaintained `chrono-tz`.
//! Supported: `FREQ` YEARLY, MONTHLY, WEEKLY, DAILY and HOURLY, `INTERVAL`,
//! `COUNT`, `UNTIL` (as a UTC instant), `WKST`, `BYMONTH`, `BYWEEKNO`,
//! `BYYEARDAY`, `BYMONTHDAY`, `BYDAY` (with ordinals for MONTHLY and YEARLY),
//! `BYHOUR`, `BYMINUTE`, `BYSECOND` and `BYSETPOS`. Anything else (including
//! `SECONDLY`, `MINUTELY`, `RSCALE`, `SKIP`, `BYEASTER`) is refused.
//!
//! The generator walks one period at a time and keeps defaults and filters
//! in the style of python-dateutil: an instance that does not match the rule
//! is not produced even when it is `DTSTART`. Every period that yields
//! nothing counts toward a cap, so a rule that can never match ends.

use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span};
use std::collections::VecDeque;

/// Most items one `BY...` list may hold.
const MAX_LIST: usize = 400;
/// Longest accepted rule text.
const MAX_RULE: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Freq {
    Yearly,
    Monthly,
    Weekly,
    Daily,
    Hourly,
}

/// A parsed rule bound to its `DTSTART`.
#[derive(Clone, Debug)]
pub(crate) struct RuleSet {
    start: DateTime,
    tz: Option<TimeZone>,
    freq: Freq,
    interval: i64,
    count: Option<u64>,
    until: Option<i64>,
    wkst: Weekday,
    bymonth: Vec<i8>,
    byweekno: Vec<i8>,
    byyearday: Vec<i16>,
    bymonthday: Vec<i8>,
    byday: Vec<(i8, Weekday)>,
    byhour: Vec<i8>,
    byminute: Vec<i8>,
    bysecond: Vec<i8>,
    bysetpos: Vec<i16>,
}

fn signed(value: &str, max: i32) -> Option<Vec<i32>> {
    let items: Vec<&str> = value.split(',').collect();
    if items.is_empty() || items.len() > MAX_LIST {
        return None;
    }
    let mut out = Vec::new();
    for item in items {
        let n: i32 = item.trim().parse().ok()?;
        if n == 0 || n.abs() > max {
            return None;
        }
        out.push(n);
    }
    out.sort_unstable();
    out.dedup();
    Some(out)
}

fn unsigned(value: &str, max: i32) -> Option<Vec<i32>> {
    let items: Vec<&str> = value.split(',').collect();
    if items.is_empty() || items.len() > MAX_LIST {
        return None;
    }
    let mut out = Vec::new();
    for item in items {
        let n: i32 = item.trim().parse().ok()?;
        if !(0..=max).contains(&n) {
            return None;
        }
        out.push(n);
    }
    out.sort_unstable();
    out.dedup();
    Some(out)
}

fn weekday(code: &str) -> Option<Weekday> {
    Some(match code {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}

fn byday(value: &str) -> Option<Vec<(i8, Weekday)>> {
    let items: Vec<&str> = value.split(',').collect();
    if items.is_empty() || items.len() > MAX_LIST {
        return None;
    }
    let mut out = Vec::new();
    for item in items {
        let item = item.trim().to_ascii_uppercase();
        if item.len() < 2 || !item.is_char_boundary(item.len() - 2) {
            return None;
        }
        let (num, code) = item.split_at(item.len() - 2);
        let day = weekday(code)?;
        let ordinal: i32 = if num.is_empty() {
            0
        } else {
            let n: i32 = num.parse().ok()?;
            if n == 0 || n.abs() > 53 {
                return None;
            }
            n
        };
        out.push((i8::try_from(ordinal).ok()?, day));
    }
    out.sort_by_key(|(n, d)| (*n, d.to_monday_zero_offset()));
    out.dedup();
    Some(out)
}

fn cast<T: TryFrom<i32>>(values: Vec<i32>) -> Option<Vec<T>> {
    values.into_iter().map(|v| T::try_from(v).ok()).collect()
}

impl RuleSet {
    /// Parses a rule whose `UNTIL` is already a UTC `YYYYMMDDTHHMMSSZ`
    /// (see `recur::normalize_rule`). `None` for anything unsupported.
    pub(crate) fn parse(rule: &str, start: DateTime, tz: Option<TimeZone>) -> Option<RuleSet> {
        if rule.len() > MAX_RULE {
            return None;
        }
        let mut set = RuleSet {
            start,
            tz,
            freq: Freq::Daily,
            interval: 1,
            count: None,
            until: None,
            wkst: Weekday::Monday,
            bymonth: Vec::new(),
            byweekno: Vec::new(),
            byyearday: Vec::new(),
            bymonthday: Vec::new(),
            byday: Vec::new(),
            byhour: Vec::new(),
            byminute: Vec::new(),
            bysecond: Vec::new(),
            bysetpos: Vec::new(),
        };
        let mut freq = None;
        let mut seen: Vec<&str> = Vec::new();
        for part in rule.split(';').filter(|p| !p.trim().is_empty()) {
            let (key, value) = part.split_once('=')?;
            let key = key.trim();
            if seen.contains(&key) {
                return None;
            }
            seen.push(key);
            let value = value.trim();
            match key {
                "FREQ" => {
                    freq = Some(match value.to_ascii_uppercase().as_str() {
                        "YEARLY" => Freq::Yearly,
                        "MONTHLY" => Freq::Monthly,
                        "WEEKLY" => Freq::Weekly,
                        "DAILY" => Freq::Daily,
                        "HOURLY" => Freq::Hourly,
                        _ => return None,
                    });
                }
                "INTERVAL" => {
                    let n: u32 = value.parse().ok()?;
                    if n == 0 || n > 1_000_000 {
                        return None;
                    }
                    set.interval = i64::from(n);
                }
                "COUNT" => {
                    let n: u64 = value.parse().ok()?;
                    if n == 0 {
                        return None;
                    }
                    set.count = Some(n);
                }
                "UNTIL" => {
                    let raw = value.strip_suffix(['Z', 'z'])?;
                    let dt = DateTime::strptime("%Y%m%dT%H%M%S", raw).ok()?;
                    set.until = Some(
                        TimeZone::UTC
                            .to_ambiguous_timestamp(dt)
                            .compatible()
                            .ok()?
                            .as_second(),
                    );
                }
                "WKST" => set.wkst = weekday(&value.to_ascii_uppercase())?,
                "BYMONTH" => set.bymonth = cast(unsigned(value, 12)?)?,
                "BYWEEKNO" => set.byweekno = cast(signed(value, 53)?)?,
                "BYYEARDAY" => set.byyearday = cast(signed(value, 366)?)?,
                "BYMONTHDAY" => set.bymonthday = cast(signed(value, 31)?)?,
                "BYDAY" => set.byday = byday(value)?,
                "BYHOUR" => set.byhour = cast(unsigned(value, 23)?)?,
                "BYMINUTE" => set.byminute = cast(unsigned(value, 59)?)?,
                "BYSECOND" => set.bysecond = cast(unsigned(value, 59)?)?,
                "BYSETPOS" => set.bysetpos = cast(signed(value, 366)?)?,
                _ => return None,
            }
        }
        set.freq = freq?;
        if set.count.is_some() && set.until.is_some() {
            return None;
        }
        if !set.byweekno.is_empty() && set.freq != Freq::Yearly {
            return None;
        }
        if set.bymonth.len() != set.bymonth.iter().filter(|m| (1..=12).contains(*m)).count() {
            return None;
        }
        // Defaults taken from DTSTART when no day rule is given.
        if set.byweekno.is_empty()
            && set.byyearday.is_empty()
            && set.bymonthday.is_empty()
            && set.byday.is_empty()
        {
            match set.freq {
                Freq::Yearly => {
                    if set.bymonth.is_empty() {
                        set.bymonth = vec![set.start.month()];
                    }
                    set.bymonthday = vec![set.start.day()];
                }
                Freq::Monthly => set.bymonthday = vec![set.start.day()],
                Freq::Weekly => set.byday = vec![(0, set.start.weekday())],
                Freq::Daily | Freq::Hourly => {}
            }
        }
        Some(set)
    }

    /// Instants (Unix seconds) in order.
    pub(crate) fn iter(&self) -> Walk<'_> {
        Walk {
            set: self,
            period: 0,
            buffer: VecDeque::new(),
            emitted: 0,
            empties: 0,
            done: false,
        }
    }

    fn empty_cap(&self) -> u32 {
        match self.freq {
            Freq::Yearly => 250,
            Freq::Monthly => 3_000,
            Freq::Weekly => 6_000,
            Freq::Daily => 12_000,
            Freq::Hourly => 100_000,
        }
    }

    fn to_instant(&self, local: DateTime) -> i64 {
        match &self.tz {
            Some(tz) => crate::model::resolve_local(tz, local).as_second(),
            None => TimeZone::UTC
                .to_ambiguous_timestamp(local)
                .compatible()
                .map(|t| t.as_second())
                .unwrap_or(0),
        }
    }

    fn week1_start(&self, year: i16) -> Option<Date> {
        let jan1 = Date::new(year, 1, 1).ok()?;
        let offset = i64::from(
            (jan1.weekday().to_monday_zero_offset() - self.wkst.to_monday_zero_offset())
                .rem_euclid(7),
        );
        if offset <= 3 {
            add_days(jan1, -offset)
        } else {
            add_days(jan1, 7 - offset)
        }
    }

    /// Week-numbering year, week number and weeks in that year of `date`.
    fn week_of(&self, date: Date) -> Option<(i16, i64, i64)> {
        let year = date.year();
        let this = self.week1_start(year)?;
        let next = self.week1_start(year.checked_add(1)?)?;
        let iso_year = if date >= next {
            year + 1
        } else if date < this {
            year - 1
        } else {
            year
        };
        let first = self.week1_start(iso_year)?;
        let after = self.week1_start(iso_year.checked_add(1)?)?;
        let number = days_between(first, date) / 7 + 1;
        let total = days_between(first, after) / 7;
        Some((iso_year, number, total))
    }

    fn ordinal_scope_is_month(&self) -> Option<bool> {
        match self.freq {
            Freq::Monthly => Some(true),
            Freq::Yearly => Some(!self.bymonth.is_empty()),
            _ => None,
        }
    }

    fn day_matches(&self, date: Date, period_year: i16) -> bool {
        if !self.bymonth.is_empty() && !self.bymonth.contains(&date.month()) {
            return false;
        }
        let in_month = i16::from(date.days_in_month());
        if !self.bymonthday.is_empty() {
            let day = i16::from(date.day());
            let from_end = day - in_month - 1;
            if !self.bymonthday.iter().any(|n| {
                let n = i16::from(*n);
                n == day || n == from_end
            }) {
                return false;
            }
        }
        if !self.byyearday.is_empty() {
            let doy = date.day_of_year();
            let from_end = doy - date.days_in_year() - 1;
            if !self.byyearday.iter().any(|n| *n == doy || *n == from_end) {
                return false;
            }
        }
        if !self.byweekno.is_empty() {
            let Some((iso_year, number, total)) = self.week_of(date) else {
                return false;
            };
            if iso_year != period_year
                || !self.byweekno.iter().any(|n| {
                    let n = i64::from(*n);
                    n == number || n == number - total - 1
                })
            {
                return false;
            }
        }
        if !self.byday.is_empty() {
            let scope = self.ordinal_scope_is_month();
            let (pos, len) = match scope {
                Some(true) => (i16::from(date.day()), in_month),
                Some(false) => (date.day_of_year(), date.days_in_year()),
                None => (0, 0),
            };
            let ok = self.byday.iter().any(|(ordinal, day)| {
                if *day != date.weekday() {
                    return false;
                }
                let ordinal = i16::from(*ordinal);
                if ordinal == 0 || scope.is_none() {
                    return true;
                }
                if ordinal > 0 {
                    (pos - 1) / 7 + 1 == ordinal
                } else {
                    (len - pos) / 7 + 1 == -ordinal
                }
            });
            if !ok {
                return false;
            }
        }
        true
    }

    fn times(&self, only_hour: Option<i8>) -> Vec<Time> {
        let hours: Vec<i8> = match only_hour {
            Some(h) => {
                if !self.byhour.is_empty() && !self.byhour.contains(&h) {
                    return Vec::new();
                }
                vec![h]
            }
            None if self.byhour.is_empty() => vec![self.start.hour()],
            None => self.byhour.clone(),
        };
        let minutes = if self.byminute.is_empty() {
            vec![self.start.minute()]
        } else {
            self.byminute.clone()
        };
        let seconds = if self.bysecond.is_empty() {
            vec![self.start.second()]
        } else {
            self.bysecond.clone()
        };
        let mut out = Vec::new();
        for h in &hours {
            for m in &minutes {
                for s in &seconds {
                    if let Ok(time) = Time::new(*h, *m, *s, 0) {
                        out.push(time);
                    }
                }
            }
        }
        out
    }

    /// Candidate local times of period `p`; `None` when the calendar range
    /// is exhausted.
    fn period(&self, p: i64) -> Option<Vec<DateTime>> {
        let offset = p.checked_mul(self.interval)?;
        let start_date = self.start.date();
        let mut days: Vec<(Date, i16)> = Vec::new();
        let mut hour = None;
        match self.freq {
            Freq::Yearly => {
                let year = i16::try_from(i64::from(start_date.year()).checked_add(offset)?).ok()?;
                let first = Date::new(year, 1, 1).ok()?;
                let total = i64::from(first.days_in_year());
                let (from, to) = if self.byweekno.is_empty() {
                    (0, total)
                } else {
                    (-7, total + 7)
                };
                for n in from..to {
                    if let Some(day) = add_days(first, n) {
                        days.push((day, year));
                    }
                }
            }
            Freq::Monthly => {
                let index = i64::from(start_date.year())
                    .checked_mul(12)?
                    .checked_add(i64::from(start_date.month()) - 1)?
                    .checked_add(offset)?;
                let year = i16::try_from(index.div_euclid(12)).ok()?;
                let month = i8::try_from(index.rem_euclid(12) + 1).ok()?;
                let first = Date::new(year, month, 1).ok()?;
                for n in 0..i64::from(first.days_in_month()) {
                    days.push((add_days(first, n)?, year));
                }
            }
            Freq::Weekly => {
                let back = i64::from(
                    (start_date.weekday().to_monday_zero_offset()
                        - self.wkst.to_monday_zero_offset())
                    .rem_euclid(7),
                );
                let first = add_days(add_days(start_date, -back)?, offset.checked_mul(7)?)?;
                for n in 0..7 {
                    let day = add_days(first, n)?;
                    days.push((day, day.year()));
                }
            }
            Freq::Daily => {
                let day = add_days(start_date, offset)?;
                days.push((day, day.year()));
            }
            Freq::Hourly => {
                let base = self.start.date().at(self.start.hour(), 0, 0, 0);
                let current = base
                    .checked_add(SignedDuration::from_hours(offset.checked_mul(1)?))
                    .ok()?;
                days.push((current.date(), current.year()));
                hour = Some(current.hour());
            }
        }
        let times = self.times(hour);
        let mut out = Vec::new();
        for (date, year) in days {
            if !self.day_matches(date, year) {
                continue;
            }
            for time in &times {
                out.push(date.to_datetime(*time));
            }
        }
        out.sort();
        out.dedup();
        if !self.bysetpos.is_empty() {
            let len = i64::try_from(out.len()).ok()?;
            let mut picked: Vec<DateTime> = Vec::new();
            for pos in &self.bysetpos {
                let pos = i64::from(*pos);
                let index = if pos > 0 { pos - 1 } else { len + pos };
                if (0..len).contains(&index) {
                    picked.push(out[usize::try_from(index).ok()?]);
                }
            }
            picked.sort();
            picked.dedup();
            out = picked;
        }
        out.retain(|local| *local >= self.start);
        Some(out)
    }
}

fn add_days(date: Date, days: i64) -> Option<Date> {
    date.checked_add(Span::new().try_days(days).ok()?).ok()
}

fn days_between(from: Date, to: Date) -> i64 {
    from.duration_until(to).as_secs() / 86_400
}

/// Lazy walk over the instants of a [`RuleSet`].
pub(crate) struct Walk<'a> {
    set: &'a RuleSet,
    period: i64,
    buffer: VecDeque<i64>,
    emitted: u64,
    empties: u32,
    done: bool,
}

impl Iterator for Walk<'_> {
    type Item = i64;

    fn next(&mut self) -> Option<i64> {
        loop {
            if let Some(instant) = self.buffer.pop_front() {
                self.emitted += 1;
                return Some(instant);
            }
            if self.done {
                return None;
            }
            let Some(local) = self.set.period(self.period) else {
                self.done = true;
                return None;
            };
            self.period += 1;
            if local.is_empty() {
                self.empties += 1;
                if self.empties > self.set.empty_cap() {
                    self.done = true;
                }
                continue;
            }
            self.empties = 0;
            let mut instants: Vec<i64> =
                local.into_iter().map(|l| self.set.to_instant(l)).collect();
            // A DST change can reorder neighbours by an hour.
            instants.sort_unstable();
            instants.dedup();
            if let Some(until) = self.set.until {
                if let Some(cut) = instants.iter().position(|t| *t > until) {
                    instants.truncate(cut);
                    self.done = true;
                }
            }
            if let Some(count) = self.set.count {
                let room = count.saturating_sub(self.emitted);
                let room = usize::try_from(room).unwrap_or(usize::MAX);
                if instants.len() >= room {
                    instants.truncate(room);
                    self.done = true;
                }
            }
            self.buffer.extend(instants);
        }
    }
}
