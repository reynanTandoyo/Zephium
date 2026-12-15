//! Reading view over one calendar's cached events. An instance of a series
//! that a provider stores as its own resource (Microsoft Graph keeps every
//! occurrence under its own id, beside the series master when the delta sends
//! the master too) is folded into that master as an override, so each
//! occurrence is listed once. A folded instance that lacks the series' title,
//! notes, place, people, link or reminders takes them from the master, and an
//! instance of an all-day series sent as midnight-to-midnight UTC is all-day
//! again. Stored resources are never changed.

use crate::ical::MAX_LIST;
use crate::model::{Event, EventTime, TimeKind};
use crate::recur::same_time;
use jiff::civil::Time;
use std::borrow::Cow;
use std::collections::HashMap;

/// Folds the stored instances of each series in `events` into their master,
/// for reading. Input order is kept. Untouched events are borrowed; a master
/// that received instances is an owned copy carrying them as overrides. An
/// instance already overridden inside its master is dropped. Past
/// [`MAX_LIST`] overrides the instance stays as it is.
pub(crate) fn fold_instances<'a>(
    events: impl IntoIterator<Item = &'a Event>,
) -> Vec<Cow<'a, Event>> {
    let all: Vec<&Event> = events.into_iter().collect();
    let mut masters: HashMap<&str, usize> = HashMap::new();
    for (at, event) in all.iter().enumerate() {
        if event.is_recurring() && event.recurrence_id.is_none() {
            masters.entry(event.uid.as_str()).or_insert(at);
        }
    }
    let mut folded: HashMap<usize, Event> = HashMap::new();
    let mut gone = vec![false; all.len()];
    for (at, event) in all.iter().enumerate() {
        let Some(id) = event.recurrence_id.as_ref() else {
            continue;
        };
        if event.is_recurring() {
            continue;
        }
        let Some(&home) = masters.get(event.uid.as_str()) else {
            continue;
        };
        let current: &Event = folded.get(&home).unwrap_or(all[home]);
        if current.overrides.iter().any(|item| {
            item.recurrence_id
                .as_ref()
                .is_some_and(|known| same_time(known, id))
        }) {
            gone[at] = true;
            continue;
        }
        if current.overrides.len() >= MAX_LIST {
            continue;
        }
        let inherited = inherit(all[home], event);
        folded
            .entry(home)
            .or_insert_with(|| Event::clone(all[home]))
            .overrides
            .push(inherited);
        gone[at] = true;
    }
    all.into_iter()
        .enumerate()
        .filter(|(at, _)| !gone[*at])
        .map(|(at, event)| match folded.remove(&at) {
            Some(master) => Cow::Owned(master),
            None => Cow::Borrowed(event),
        })
        .collect()
}

/// What a folded instance lacks comes from its master. Its own times, status
/// and RECURRENCE-ID stay.
fn inherit(master: &Event, instance: &Event) -> Event {
    let mut item = instance.clone();
    if item.summary.trim().is_empty() {
        item.summary.clone_from(&master.summary);
    }
    if item.description.trim().is_empty() {
        item.description.clone_from(&master.description);
    }
    if item.location.trim().is_empty() {
        item.location.clone_from(&master.location);
    }
    if item.organizer.is_none() {
        item.organizer.clone_from(&master.organizer);
    }
    if item.attendees.is_empty() {
        item.attendees.clone_from(&master.attendees);
    }
    if item.url.is_none() {
        item.url.clone_from(&master.url);
    }
    if item.alarms.is_empty() {
        item.alarms.clone_from(&master.alarms);
    }
    if master.start.is_date() && utc_midnight(&item.start) && utc_midnight(&item.end) {
        let start = item.start.local.date();
        let end = item.end.local.date();
        item.start = EventTime::date(start);
        item.end = if end > start {
            EventTime::date(end)
        } else {
            start
                .tomorrow()
                .map_or_else(|_| item.start.clone(), EventTime::date)
        };
    }
    item.overrides.clear();
    item
}

/// Midnight UTC: how Graph sends a day of an all-day series when the
/// occurrence comes without isAllDay.
fn utc_midnight(time: &EventTime) -> bool {
    time.kind == TimeKind::Utc && time.local.time() == Time::MIN
}
