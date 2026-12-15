use super::utc;
use crate::fold::fold_instances;
use crate::ical::{parse_calendar, MAX_LIST};
use crate::model::{Event, EventTime};
use crate::recur::expand;
use jiff::civil::date;
use jiff::SignedDuration;
use std::borrow::Cow;

fn one(text: &str) -> Event {
    parse_calendar(text).expect("parse").remove(0)
}

/// A series master as Graph's delta sends it: all-day, with its own title.
fn master(uid: &str, start: &str, end: &str, rule: &str, summary: &str) -> Event {
    one(&format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Zephium//Calendar//EN\r\n\
         BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20261215T081951Z\r\n\
         DTSTART;VALUE=DATE:{start}\r\nDTEND;VALUE=DATE:{end}\r\nSUMMARY:{summary}\r\n\
         LOCATION:Deutschland\r\nSTATUS:CONFIRMED\r\nSEQUENCE:0\r\nRRULE:{rule}\r\n\
         END:VEVENT\r\nEND:VCALENDAR\r\n"
    ))
}

/// The stored shape of one occurrence that Graph sends without a subject or
/// isAllDay: midnight UTC start and end, no SUMMARY text.
fn sparse_text(uid: &str, day: &str, next: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Zephium//Calendar//EN\r\n\
         BEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20261215T081951Z\r\n\
         RECURRENCE-ID:{day}T000000Z\r\nDTSTART:{day}T000000Z\r\nDTEND:{next}T000000Z\r\n\
         SUMMARY:\r\nSTATUS:CONFIRMED\r\nSEQUENCE:0\r\n\
         END:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

fn sparse(uid: &str, day: &str, next: &str) -> Event {
    one(&sparse_text(uid, day, next))
}

const SERIES_RULE: &str = "FREQ=YEARLY;BYMONTHDAY=6;BYMONTH=1";

#[test]
fn a_sparse_graph_instance_folds_into_its_all_day_series() {
    let stored = [
        master(
            "AQMkSERIES1",
            "20120106",
            "20120107",
            SERIES_RULE,
            "Heilige Drei Könige",
        ),
        sparse("AQMkSERIES1", "20270106", "20270107"),
    ];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 1);
    assert!(matches!(out[0], Cow::Owned(_)));
    assert_eq!(out[0].overrides.len(), 1);
    let item = &out[0].overrides[0];
    assert_eq!(item.summary, "Heilige Drei Könige");
    assert_eq!(item.location, "Deutschland");
    assert!(item.start.is_date());
    assert_eq!(item.start.local.date(), date(2027, 1, 6));
    assert_eq!(item.end.local.date(), date(2027, 1, 7));

    let found = expand(
        &out[0],
        utc("2027-01-04T00:00:00Z"),
        utc("2027-01-09T00:00:00Z"),
        100,
    );
    assert_eq!(found.occurrences.len(), 1);
    let occurrence = &found.occurrences[0];
    assert_eq!(occurrence.event.summary, "Heilige Drei Könige");
    assert!(occurrence.start.is_date());
    assert_eq!(occurrence.start.local.date(), date(2027, 1, 6));
}

#[test]
fn silvester_and_new_year_fold_like_the_stored_rows() {
    let stored = [
        master(
            "AQMkSILVESTER",
            "20121231",
            "20130101",
            "FREQ=YEARLY;BYMONTHDAY=31;BYMONTH=12",
            "Silvester",
        ),
        master(
            "AQMkNEUJAHR",
            "20120101",
            "20120102",
            "FREQ=YEARLY;BYMONTHDAY=1;BYMONTH=1",
            "Neujahrstag",
        ),
        sparse("AQMkSILVESTER", "20261231", "20270101"),
        sparse("AQMkNEUJAHR", "20270101", "20270102"),
    ];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 2);

    let mut days = Vec::new();
    for event in &out {
        let found = expand(
            event,
            utc("2026-12-29T00:00:00Z"),
            utc("2027-01-04T00:00:00Z"),
            100,
        );
        assert_eq!(found.occurrences.len(), 1);
        let occurrence = &found.occurrences[0];
        assert!(occurrence.start.is_date());
        days.push((
            occurrence.event.summary.clone(),
            occurrence.start.local.date(),
        ));
    }
    assert_eq!(
        days,
        [
            ("Silvester".to_owned(), date(2026, 12, 31)),
            ("Neujahrstag".to_owned(), date(2027, 1, 1)),
        ]
    );
}

#[test]
fn an_instance_with_its_own_title_and_time_keeps_them() {
    let moved = one(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:AQMkSERIES1\r\n\
         RECURRENCE-ID:20270106T000000Z\r\nDTSTART:20270107T090000Z\r\n\
         DTEND:20270107T100000Z\r\nSUMMARY:Moved\r\nSTATUS:CONFIRMED\r\n\
         END:VEVENT\r\nEND:VCALENDAR\r\n",
    );
    let stored = [
        master(
            "AQMkSERIES1",
            "20120106",
            "20120107",
            SERIES_RULE,
            "Heilige Drei Könige",
        ),
        moved,
    ];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 1);
    let found = expand(
        &out[0],
        utc("2027-01-04T00:00:00Z"),
        utc("2027-01-09T00:00:00Z"),
        100,
    );
    assert_eq!(found.occurrences.len(), 1);
    let occurrence = &found.occurrences[0];
    assert_eq!(occurrence.event.summary, "Moved");
    assert!(!occurrence.start.is_date());
    assert_eq!(occurrence.start.to_utc(), utc("2027-01-07T09:00:00Z"));
}

#[test]
fn a_timed_series_instance_matches_by_instant() {
    let series = one(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:WEEKLY1\r\n\
         DTSTART:20270104T090000Z\r\nDTEND:20270104T093000Z\r\nSUMMARY:Standup\r\n\
         RRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    );
    let instance = one(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:WEEKLY1\r\n\
         RECURRENCE-ID:20270111T090000Z\r\nDTSTART:20270111T090000Z\r\n\
         DTEND:20270111T093000Z\r\nSUMMARY:\r\nSTATUS:CONFIRMED\r\n\
         END:VEVENT\r\nEND:VCALENDAR\r\n",
    );
    let stored = [series, instance];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 1);
    let found = expand(
        &out[0],
        utc("2027-01-10T00:00:00Z"),
        utc("2027-01-13T00:00:00Z"),
        100,
    );
    assert_eq!(found.occurrences.len(), 1);
    let occurrence = &found.occurrences[0];
    assert_eq!(occurrence.event.summary, "Standup");
    assert!(!occurrence.start.is_date());
    assert_eq!(occurrence.start.to_utc(), utc("2027-01-11T09:00:00Z"));
}

#[test]
fn a_cancelled_instance_hides_its_day() {
    let cancelled = one(&sparse_text("AQMkSERIES1", "20270106", "20270107")
        .replace("STATUS:CONFIRMED", "STATUS:CANCELLED"));
    let stored = [
        master(
            "AQMkSERIES1",
            "20120106",
            "20120107",
            SERIES_RULE,
            "Heilige Drei Könige",
        ),
        cancelled,
    ];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 1);
    let found = expand(
        &out[0],
        utc("2027-01-04T00:00:00Z"),
        utc("2027-01-09T00:00:00Z"),
        100,
    );
    assert!(found.occurrences.is_empty());
}

#[test]
fn a_lone_instance_without_its_master_stays_as_it_is() {
    let lone = sparse("AQMkSERIES1", "20270106", "20270107");
    let out = fold_instances([&lone]);
    assert_eq!(out.len(), 1);
    assert!(matches!(out[0], Cow::Borrowed(_)));
    assert!(out[0].summary.is_empty());
    assert!(out[0].recurrence_id.is_some());
}

#[test]
fn a_master_of_another_uid_is_not_used() {
    let stored = [
        master(
            "AQMkOTHER1",
            "20120106",
            "20120107",
            SERIES_RULE,
            "Heilige Drei Könige",
        ),
        sparse("AQMkSERIES1", "20270106", "20270107"),
    ];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|event| matches!(event, Cow::Borrowed(_))));
    assert!(out[0].overrides.is_empty());
}

#[test]
fn a_single_event_with_the_same_uid_is_not_a_master() {
    let single = one(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:AQMkSERIES1\r\n\
         DTSTART;VALUE=DATE:20120106\r\nDTEND;VALUE=DATE:20120107\r\n\
         SUMMARY:Heilige Drei Könige\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
    );
    let stored = [single, sparse("AQMkSERIES1", "20270106", "20270107")];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|event| matches!(event, Cow::Borrowed(_))));
}

#[test]
fn an_instance_already_overridden_in_its_master_is_dropped() {
    let resource = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
        BEGIN:VEVENT\r\nUID:AQMkSERIES1\r\nDTSTART;VALUE=DATE:20120106\r\n\
        DTEND;VALUE=DATE:20120107\r\nSUMMARY:Heilige Drei Könige\r\n\
        RRULE:FREQ=YEARLY;BYMONTHDAY=6;BYMONTH=1\r\nEND:VEVENT\r\n\
        BEGIN:VEVENT\r\nUID:AQMkSERIES1\r\nRECURRENCE-ID;VALUE=DATE:20270106\r\n\
        DTSTART;VALUE=DATE:20270106\r\nDTEND;VALUE=DATE:20270107\r\n\
        SUMMARY:Dreikönigstag\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let stored = parse_calendar(resource).expect("parse");
    let instance = sparse("AQMkSERIES1", "20270106", "20270107");
    let out = fold_instances(stored.iter().chain(std::iter::once(&instance)));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].overrides.len(), 1);
    assert_eq!(out[0].overrides[0].summary, "Dreikönigstag");
}

#[test]
fn overrides_beyond_the_cap_leave_the_instance_alone() {
    let instance = sparse("AQMkSERIES1", "20270106", "20270107");
    let mut big = master(
        "AQMkSERIES1",
        "20120106",
        "20120107",
        SERIES_RULE,
        "Heilige Drei Könige",
    );
    for n in 0..MAX_LIST as i64 {
        let mut item = instance.clone();
        item.recurrence_id = Some(EventTime::utc(
            utc("2030-01-06T00:00:00Z") + SignedDuration::from_hours(24 * n),
        ));
        big.overrides.push(item);
    }
    let out = fold_instances([&big, &instance]);
    assert_eq!(out.len(), 2);
    assert!(matches!(out[1], Cow::Borrowed(_)));
    assert!(out[1].recurrence_id.is_some());
}

#[test]
fn fold_keeps_order_and_borrows_untouched_events() {
    let lunch = one(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:AQMkPLAIN1\r\n\
         DTSTART:20270201T090000Z\r\nDTEND:20270201T100000Z\r\nSUMMARY:Lunch\r\n\
         END:VEVENT\r\nEND:VCALENDAR\r\n",
    );
    let stored = [
        lunch,
        master(
            "AQMkSERIES1",
            "20120106",
            "20120107",
            SERIES_RULE,
            "Heilige Drei Könige",
        ),
        sparse("AQMkSERIES1", "20270106", "20270107"),
    ];
    let out = fold_instances(stored.iter());
    assert_eq!(out.len(), 2);
    assert!(matches!(out[0], Cow::Borrowed(_)));
    assert!(matches!(out[1], Cow::Owned(_)));
    assert_eq!(out[0].summary, "Lunch");
    assert_eq!(out[1].overrides.len(), 1);
}
