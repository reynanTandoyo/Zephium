use super::utc;
use crate::ical::parse_calendar;
use crate::model::Event;
use crate::recur::{expand, expand_within, validate_rule};
use jiff::{SignedDuration, Timestamp};

fn events(body: &str) -> Vec<Event> {
    parse_calendar(&format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n"
    ))
    .expect("parse")
}

fn starts(event: &Event, from: &str, to: &str) -> Vec<Timestamp> {
    let expansion = expand(event, utc(from), utc(to), 1_000);
    let mut out: Vec<_> = expansion
        .occurrences
        .iter()
        .map(|occurrence| occurrence.start.to_utc())
        .collect();
    out.sort();
    out
}

const WEEKLY: &str = "BEGIN:VEVENT\r\nUID:w@x\r\nSUMMARY:Sync\r\n\
    DTSTART;TZID=Europe/Berlin:20260105T090000\r\nDTEND;TZID=Europe/Berlin:20260105T100000\r\n\
    RRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=6\r\n";

#[test]
fn weekly_rule_with_exdate() {
    let event = events(&format!(
        "{WEEKLY}EXDATE;TZID=Europe/Berlin:20260107T090000\r\nEND:VEVENT\r\n"
    ))
    .remove(0);
    // Jan 5, 7, 12, 14, 19, 21 at 09:00 Berlin (08:00Z); Jan 7 excluded.
    let got = starts(&event, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z");
    let want: Vec<_> = [
        "2026-01-05T08:00:00Z",
        "2026-01-12T08:00:00Z",
        "2026-01-14T08:00:00Z",
        "2026-01-19T08:00:00Z",
        "2026-01-21T08:00:00Z",
    ]
    .iter()
    .map(|s| utc(s))
    .collect();
    assert_eq!(got, want);
}

#[test]
fn range_filters_occurrences_and_keeps_the_duration() {
    let event = events(&format!("{WEEKLY}END:VEVENT\r\n")).remove(0);
    let expansion = expand(
        &event,
        utc("2026-01-12T00:00:00Z"),
        utc("2026-01-13T00:00:00Z"),
        1_000,
    );
    assert_eq!(expansion.occurrences.len(), 1);
    let occurrence = &expansion.occurrences[0];
    assert_eq!(occurrence.end.to_utc(), utc("2026-01-12T09:00:00Z"));
    assert!(occurrence.instance.is_some());
    // An occurrence that started before the range but still runs is included.
    let running = expand(
        &event,
        utc("2026-01-12T08:30:00Z"),
        utc("2026-01-12T08:40:00Z"),
        1_000,
    );
    assert_eq!(running.occurrences.len(), 1);
}

#[test]
fn override_replaces_and_moves_one_occurrence() {
    let event = events(&format!(
        "{WEEKLY}END:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:w@x\r\nSUMMARY:Sync (moved)\r\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20260112T090000\r\n\
         DTSTART;TZID=Europe/Berlin:20260113T140000\r\nDTEND;TZID=Europe/Berlin:20260113T150000\r\n\
         END:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:w@x\r\nSUMMARY:Sync (cancelled)\r\nSTATUS:CANCELLED\r\n\
         RECURRENCE-ID;TZID=Europe/Berlin:20260114T090000\r\n\
         DTSTART;TZID=Europe/Berlin:20260114T090000\r\nEND:VEVENT\r\n"
    ))
    .remove(0);
    let expansion = expand(
        &event,
        utc("2026-01-10T00:00:00Z"),
        utc("2026-01-16T00:00:00Z"),
        1_000,
    );
    let mut found: Vec<(Timestamp, String)> = expansion
        .occurrences
        .iter()
        .map(|o| (o.start.to_utc(), o.event.summary.clone()))
        .collect();
    found.sort();
    // Jan 12 09:00 is gone, the moved one shows at Jan 13 14:00 (13:00Z) and
    // the cancelled Jan 14 instance is neither shown nor regenerated.
    assert_eq!(
        found,
        vec![(utc("2026-01-13T13:00:00Z"), "Sync (moved)".to_owned())]
    );
}

#[test]
fn monthly_rules() {
    let day31 = events(
        "BEGIN:VEVENT\r\nUID:m@x\r\nDTSTART:20260131T100000Z\r\nDTEND:20260131T110000Z\r\n\
         RRULE:FREQ=MONTHLY;BYMONTHDAY=31\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(&day31, "2026-01-01T00:00:00Z", "2026-07-01T00:00:00Z"),
        vec![
            utc("2026-01-31T10:00:00Z"),
            utc("2026-03-31T10:00:00Z"),
            utc("2026-05-31T10:00:00Z")
        ]
    );
    let second_tuesday = events(
        "BEGIN:VEVENT\r\nUID:t@x\r\nDTSTART;TZID=Europe/Berlin:20260113T180000\r\n\
         DTEND;TZID=Europe/Berlin:20260113T190000\r\nRRULE:FREQ=MONTHLY;BYDAY=2TU\r\n\
         EXDATE;TZID=Europe/Berlin:20260210T180000\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(
            &second_tuesday,
            "2026-01-01T00:00:00Z",
            "2026-04-01T00:00:00Z"
        ),
        vec![utc("2026-01-13T17:00:00Z"), utc("2026-03-10T17:00:00Z")]
    );
}

#[test]
fn daylight_saving_keeps_the_wall_clock_time() {
    // Berlin switches to summer time on 2026-03-29 (02:00 -> 03:00).
    let event = events(
        "BEGIN:VEVENT\r\nUID:d@x\r\nDTSTART;TZID=Europe/Berlin:20260316T090000\r\n\
         DTEND;TZID=Europe/Berlin:20260316T100000\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(&event, "2026-03-01T00:00:00Z", "2026-05-01T00:00:00Z"),
        vec![
            utc("2026-03-16T08:00:00Z"),
            utc("2026-03-23T08:00:00Z"),
            utc("2026-03-30T07:00:00Z"),
        ]
    );
}

#[test]
fn daylight_saving_gap_moves_forward() {
    // 02:30 does not exist in Berlin on 2026-03-29.
    let event = events(
        "BEGIN:VEVENT\r\nUID:g@x\r\nDTSTART;TZID=Europe/Berlin:20260329T023000\r\n\
         DTEND;TZID=Europe/Berlin:20260329T033000\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(event.start.to_utc(), utc("2026-03-29T01:30:00Z"));
    // A repeated hour in autumn resolves to its first occurrence.
    let fold = events(
        "BEGIN:VEVENT\r\nUID:h@x\r\nDTSTART;TZID=Europe/Berlin:20261025T023000\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(fold.start.to_utc(), utc("2026-10-25T00:30:00Z"));
}

#[test]
fn all_day_recurrence_with_until_date() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:a@x\r\nDTSTART;VALUE=DATE:20260105\r\nDTEND;VALUE=DATE:20260106\r\n\
         RRULE:FREQ=DAILY;UNTIL=20260107\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let expansion = expand(
        &event,
        utc("2026-01-01T00:00:00Z"),
        utc("2026-02-01T00:00:00Z"),
        1_000,
    );
    assert_eq!(expansion.occurrences.len(), 3);
    assert!(expansion.occurrences.iter().all(|o| o.start.is_date()));
    assert_eq!(
        expansion.occurrences[2].end.local.date().to_string(),
        "2026-01-08"
    );
}

#[test]
fn rdate_adds_an_instance_and_cancelled_events_vanish() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:r@x\r\nDTSTART:20260105T100000Z\r\nDTEND:20260105T110000Z\r\n\
         RDATE:20260110T100000Z\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(&event, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
        vec![utc("2026-01-05T10:00:00Z"), utc("2026-01-10T10:00:00Z")]
    );
    let cancelled = events(
        "BEGIN:VEVENT\r\nUID:c@x\r\nDTSTART:20260105T100000Z\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert!(starts(&cancelled, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z").is_empty());
}

#[test]
fn expansion_is_bounded() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:inf@x\r\nDTSTART:20260101T100000Z\r\nDTEND:20260101T103000Z\r\n\
         RRULE:FREQ=DAILY\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let expansion = expand(
        &event,
        utc("2026-01-01T00:00:00Z"),
        utc("2030-01-01T00:00:00Z"),
        50,
    );
    assert_eq!(expansion.occurrences.len(), 50);
    assert!(expansion.truncated);
    // An empty or inverted range yields nothing.
    let none = expand(
        &event,
        utc("2026-02-01T00:00:00Z"),
        utc("2026-01-01T00:00:00Z"),
        50,
    );
    assert!(none.occurrences.is_empty());
}

#[test]
fn unusable_rule_degrades_to_the_first_instance() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:bad@x\r\nDTSTART:20260105T100000Z\r\nDTEND:20260105T110000Z\r\n\
         RRULE:FREQ=SOMETIMES\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(&event, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z").len(),
        1
    );
    assert!(validate_rule("FREQ=SOMETIMES", &event.start).is_err());
    assert!(validate_rule("FREQ=WEEKLY;BYDAY=MO", &event.start).is_ok());
}

#[test]
fn a_rule_that_repeats_within_the_hour_degrades_to_the_first_instance() {
    // Reaching a window walks every instance since DTSTART, so a rule from a
    // feed or an invitation that repeats each minute or second would hold the
    // calendar for minutes on every query. Such a rule is not expanded.
    for rule in [
        "FREQ=MINUTELY",
        "FREQ=SECONDLY",
        "freq=secondly;interval=2",
        "FREQ=DAILY;BYSECOND=0,1,2,3",
        "FREQ=DAILY;BYHOUR=0,1,2;BYMINUTE=0,1,2,3,4,5,6,7,8,9",
    ] {
        let text = format!(
            "BEGIN:VEVENT\r\nUID:fast@x\r\nDTSTART:20160105T100000Z\r\n\
             DTEND:20160105T100500Z\r\nRRULE:{rule}\r\nEND:VEVENT\r\n"
        );
        let event = events(&text).remove(0);
        let started = std::time::Instant::now();
        assert!(
            starts(&event, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z").is_empty(),
            "{rule} took {:?}",
            started.elapsed()
        );
        assert_eq!(
            starts(&event, "2016-01-01T00:00:00Z", "2016-02-01T00:00:00Z"),
            vec![utc("2016-01-05T10:00:00Z")],
            "{rule}"
        );
        assert!(validate_rule(rule, &event.start).is_err(), "{rule}");
    }
    // Hourly rules, also with a few minutes named, still repeat.
    let hourly = events(
        "BEGIN:VEVENT\r\nUID:hour@x\r\nDTSTART:20260105T100000Z\r\nDTEND:20260105T100500Z\r\n\
         RRULE:FREQ=HOURLY;BYMINUTE=0,30;BYSECOND=0;COUNT=4\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(&hourly, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z").len(),
        4
    );
}

#[test]
fn a_daily_series_from_1900_is_expanded_quickly_in_2030() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:d1900@x\r\nDTSTART:19000101T090000Z\r\nDTEND:19000101T093000Z\r\n\
         RRULE:FREQ=DAILY;COUNT=4294967295\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let started = std::time::Instant::now();
    let got = starts(&event, "2030-01-01T00:00:00Z", "2030-01-08T00:00:00Z");
    let elapsed = started.elapsed();
    let want: Vec<_> = (1..=7)
        .map(|day| utc(&format!("2030-01-0{day}T09:00:00Z")))
        .collect();
    assert_eq!(got, want);
    assert!(
        elapsed < std::time::Duration::from_millis(100),
        "took {elapsed:?}"
    );
}

#[test]
fn skipping_ahead_keeps_count_until_and_the_wall_clock() {
    use jiff::civil::Date;
    use jiff::tz::TimeZone;
    use jiff::Span;

    let counted = events(
        "BEGIN:VEVENT\r\nUID:c10k@x\r\nDTSTART:20000101T090000Z\r\nDTEND:20000101T093000Z\r\n\
         RRULE:FREQ=DAILY;COUNT=10000\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert_eq!(
        starts(&counted, "2027-05-16T00:00:00Z", "2027-05-25T00:00:00Z"),
        vec![
            utc("2027-05-16T09:00:00Z"),
            utc("2027-05-17T09:00:00Z"),
            utc("2027-05-18T09:00:00Z"),
        ]
    );

    let ended_until = events(
        "BEGIN:VEVENT\r\nUID:u1950@x\r\nDTSTART:19000101T090000Z\r\nDTEND:19000101T093000Z\r\n\
         RRULE:FREQ=DAILY;UNTIL=19500101T000000Z\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    assert!(starts(&ended_until, "2030-01-01T00:00:00Z", "2030-01-08T00:00:00Z").is_empty());

    let berlin = events(
        "BEGIN:VEVENT\r\nUID:b1950@x\r\nDTSTART;TZID=Europe/Berlin:19500102T090000\r\n\
         DTEND;TZID=Europe/Berlin:19500102T100000\r\nRRULE:FREQ=WEEKLY;INTERVAL=2\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let berlin_tz = TimeZone::get("Europe/Berlin").unwrap();
    let anchor = Date::constant(1950, 1, 2);
    let mut expected_berlin = Vec::new();
    let mut d = Date::constant(2026, 3, 16);
    let end_d = Date::constant(2026, 4, 19);
    while d <= end_d {
        if anchor.until(d).expect("days").get_days() % 14 == 0 {
            let instant = d
                .at(9, 0, 0, 0)
                .to_zoned(berlin_tz.clone())
                .expect("unambiguous")
                .timestamp();
            expected_berlin.push(instant);
        }
        d = d.tomorrow().expect("next day");
    }
    assert!(expected_berlin
        .iter()
        .any(|dt| *dt > utc("2026-03-29T00:00:00Z")));
    assert_eq!(
        starts(&berlin, "2026-03-16T00:00:00Z", "2026-04-20T00:00:00Z"),
        expected_berlin
    );

    let monthly = events(
        "BEGIN:VEVENT\r\nUID:m1990@x\r\nDTSTART:19900315T120000Z\r\nDTEND:19900315T130000Z\r\n\
         RRULE:FREQ=MONTHLY;INTERVAL=5;COUNT=200\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let m_anchor = Date::constant(1990, 3, 15);
    let win_from = utc("2026-01-01T00:00:00Z");
    let win_to = utc("2027-01-01T00:00:00Z");
    let mut expected_monthly = Vec::new();
    for i in 0_i64..200 {
        let day = m_anchor
            .checked_add(Span::new().months(5 * i))
            .expect("month");
        let dt = day
            .at(12, 0, 0, 0)
            .to_zoned(TimeZone::UTC)
            .unwrap()
            .timestamp();
        if dt >= win_from && dt < win_to {
            expected_monthly.push(dt);
        }
    }
    assert_eq!(
        starts(&monthly, "2026-01-01T00:00:00Z", "2027-01-01T00:00:00Z"),
        expected_monthly
    );
    assert_eq!(
        expected_monthly
            .first()
            .map(|d| d.to_zoned(TimeZone::UTC).month()),
        Some(1)
    );
}

#[test]
fn a_weekday_series_from_1950_is_expanded_quickly() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:wd1950@x\r\nDTSTART:19500102T090000Z\r\nDTEND:19500102T093000Z\r\n\
         RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let started = std::time::Instant::now();
    let got = starts(&event, "2030-01-07T00:00:00Z", "2030-01-14T00:00:00Z");
    let elapsed = started.elapsed();
    assert_eq!(
        got,
        vec![
            utc("2030-01-07T09:00:00Z"),
            utc("2030-01-09T09:00:00Z"),
            utc("2030-01-11T09:00:00Z"),
        ]
    );
    assert!(
        elapsed < std::time::Duration::from_millis(100),
        "took {elapsed:?}"
    );

    let counted = events(
        "BEGIN:VEVENT\r\nUID:wdc1950@x\r\nDTSTART:19500102T090000Z\r\nDTEND:19500102T093000Z\r\n\
         RRULE:FREQ=WEEKLY;BYDAY=MO;COUNT=4000\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let last = utc("1950-01-02T09:00:00Z") + SignedDuration::from_hours(24 * 7 * 3999);
    let from = (last - SignedDuration::from_hours(24 * 8)).to_string();
    let to = (last + SignedDuration::from_hours(24 * 15)).to_string();
    assert_eq!(
        starts(&counted, &from, &to),
        vec![last - SignedDuration::from_hours(24 * 7), last]
    );
}

#[test]
fn an_unskippable_series_stops_at_the_walk_budget() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:bh1900@x\r\nDTSTART:19000101T090000Z\r\nDTEND:19000101T093000Z\r\n\
         RRULE:FREQ=DAILY;BYHOUR=9,10\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let expansion = expand(
        &event,
        utc("2030-01-01T00:00:00Z"),
        utc("2030-01-08T00:00:00Z"),
        1_000,
    );
    assert!(expansion.occurrences.is_empty());
    assert!(expansion.truncated);
}

#[test]
fn a_shared_walk_budget_is_spent_across_events() {
    let event = events(
        "BEGIN:VEVENT\r\nUID:sw@x\r\nDTSTART:20260101T100000Z\r\nDTEND:20260101T103000Z\r\n\
         RRULE:FREQ=DAILY\r\nEND:VEVENT\r\n",
    )
    .remove(0);
    let from = utc("2026-01-01T00:00:00Z");
    let to = utc("2026-01-31T00:00:00Z");

    let mut walk = 3;
    let first = expand_within(&event, from, to, 1_000, &mut walk);
    assert_eq!(first.occurrences.len(), 3);
    assert!(first.truncated);
    assert_eq!(walk, 0);

    let second = expand_within(&event, from, to, 1_000, &mut walk);
    assert!(second.occurrences.is_empty());
    assert!(second.truncated);

    let full = expand(&event, from, to, 1_000);
    assert_eq!(full.occurrences.len(), 30);
    assert!(!full.truncated);
}

fn series(dtstart: &str, rule: &str, extra: &str) -> Event {
    events(&format!(
        "BEGIN:VEVENT\r\nUID:r@x\r\nSUMMARY:R\r\nDTSTART:{dtstart}\r\nDTEND:{dtstart}\r\n\
         RRULE:{rule}\r\n{extra}END:VEVENT\r\n"
    ))
    .remove(0)
}

fn days(event: &Event) -> Vec<String> {
    starts(event, "2026-01-01T00:00:00Z", "2032-01-01T00:00:00Z")
        .iter()
        .map(|t| t.to_string()[..10].to_owned())
        .collect()
}

#[test]
fn bysetpos_picks_the_last_weekday_of_each_month() {
    let event = series(
        "20260130T100000Z",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1;COUNT=3",
        "",
    );
    assert_eq!(days(&event), ["2026-01-30", "2026-02-27", "2026-03-31"]);
    let first = series(
        "20260105T100000Z",
        "FREQ=MONTHLY;BYDAY=MO;BYSETPOS=2;COUNT=2",
        "",
    );
    assert_eq!(days(&first), ["2026-01-12", "2026-02-09"]);
}

#[test]
fn byyearday_counts_from_both_ends() {
    let event = series("20260101T100000Z", "FREQ=YEARLY;BYYEARDAY=1,-1;COUNT=4", "");
    assert_eq!(
        days(&event),
        ["2026-01-01", "2026-12-31", "2027-01-01", "2027-12-31"]
    );
}

#[test]
fn byweekno_uses_iso_weeks() {
    let event = series(
        "20260511T100000Z",
        "FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO;COUNT=2",
        "",
    );
    assert_eq!(days(&event), ["2026-05-11", "2027-05-17"]);
    let last = series(
        "20261228T100000Z",
        "FREQ=YEARLY;BYWEEKNO=-1;BYDAY=MO;COUNT=2",
        "",
    );
    // 2026 has 53 ISO weeks; the last starts on Monday 28 December.
    assert_eq!(days(&last), ["2026-12-28", "2027-12-27"]);
}

#[test]
fn ordinal_weekdays_work_in_a_month_and_in_a_named_month() {
    let second_tuesday = series("20260113T100000Z", "FREQ=MONTHLY;BYDAY=2TU;COUNT=3", "");
    assert_eq!(
        days(&second_tuesday),
        ["2026-01-13", "2026-02-10", "2026-03-10"]
    );
    let thanksgiving = series(
        "20261126T100000Z",
        "FREQ=YEARLY;BYMONTH=11;BYDAY=4TH;COUNT=2",
        "",
    );
    assert_eq!(days(&thanksgiving), ["2026-11-26", "2027-11-25"]);
    let last_friday = series("20260130T100000Z", "FREQ=MONTHLY;BYDAY=-1FR;COUNT=2", "");
    assert_eq!(days(&last_friday), ["2026-01-30", "2026-02-27"]);
}

#[test]
fn interval_and_week_start_shape_weekly_rules() {
    let event = series(
        "20260102T100000Z",
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;WKST=MO;COUNT=4",
        "",
    );
    assert_eq!(
        days(&event),
        ["2026-01-02", "2026-01-12", "2026-01-16", "2026-01-26"]
    );
}

#[test]
fn until_is_inclusive_and_count_includes_excluded_dates() {
    let until = series("20260101T100000Z", "FREQ=DAILY;UNTIL=20260103T100000Z", "");
    assert_eq!(days(&until), ["2026-01-01", "2026-01-02", "2026-01-03"]);
    let count = series(
        "20260101T100000Z",
        "FREQ=DAILY;COUNT=3",
        "EXDATE:20260102T100000Z\r\n",
    );
    assert_eq!(days(&count), ["2026-01-01", "2026-01-03"]);
    let rdate = series(
        "20260101T100000Z",
        "FREQ=DAILY;COUNT=2",
        "RDATE:20260110T100000Z\r\n",
    );
    assert_eq!(days(&rdate), ["2026-01-01", "2026-01-02", "2026-01-10"]);
}

#[test]
fn leap_day_series_skip_years_without_it() {
    let event = series("20240229T100000Z", "FREQ=YEARLY;COUNT=2", "");
    let got = starts(&event, "2024-01-01T00:00:00Z", "2040-01-01T00:00:00Z");
    assert_eq!(
        got,
        [utc("2024-02-29T10:00:00Z"), utc("2028-02-29T10:00:00Z")]
    );
    let monthly = series("20260131T100000Z", "FREQ=MONTHLY;COUNT=3", "");
    assert_eq!(days(&monthly), ["2026-01-31", "2026-03-31", "2026-05-31"]);
}

#[test]
fn hourly_rules_step_by_the_interval() {
    let event = series("20260101T100000Z", "FREQ=HOURLY;INTERVAL=5;COUNT=3", "");
    let got = starts(&event, "2026-01-01T00:00:00Z", "2026-01-03T00:00:00Z");
    assert_eq!(
        got,
        [
            utc("2026-01-01T10:00:00Z"),
            utc("2026-01-01T15:00:00Z"),
            utc("2026-01-01T20:00:00Z")
        ]
    );
}

#[test]
fn byhour_and_byminute_expand_each_day() {
    let event = series(
        "20260101T090000Z",
        "FREQ=DAILY;BYHOUR=9,17;BYMINUTE=30;COUNT=3",
        "",
    );
    let got = starts(&event, "2026-01-01T00:00:00Z", "2026-01-05T00:00:00Z");
    assert_eq!(
        got,
        [
            utc("2026-01-01T09:30:00Z"),
            utc("2026-01-01T17:30:00Z"),
            utc("2026-01-02T09:30:00Z")
        ]
    );
}

#[test]
fn malformed_rules_are_refused() {
    let start = series("20260101T100000Z", "FREQ=DAILY", "").start;
    for rule in [
        "",
        "BYDAY=MO",
        "FREQ=SECONDLY",
        "FREQ=MINUTELY",
        "FREQ=FORTNIGHTLY",
        "FREQ=DAILY;INTERVAL=0",
        "FREQ=DAILY;INTERVAL=-1",
        "FREQ=DAILY;COUNT=0",
        "FREQ=DAILY;COUNT=2;UNTIL=20260201T000000Z",
        "FREQ=DAILY;COUNT=2;COUNT=3",
        "FREQ=DAILY;FOO=1",
        "FREQ=DAILY;BYHOUR=24",
        "FREQ=MONTHLY;BYMONTHDAY=32",
        "FREQ=MONTHLY;BYMONTHDAY=0",
        "FREQ=YEARLY;BYMONTH=13",
        "FREQ=YEARLY;BYMONTH=0",
        "FREQ=YEARLY;BYDAY=0MO",
        "FREQ=YEARLY;BYDAY=54MO",
        "FREQ=WEEKLY;BYDAY=XX",
        "FREQ=WEEKLY;BYWEEKNO=1",
        "FREQ=YEARLY;BYYEARDAY=367",
        "FREQ=DAILY;UNTIL=garbage",
        "FREQ=DAILY;RSCALE=HEBREW",
        "FREQ=YEARLY;BYEASTER=0",
    ] {
        assert!(validate_rule(rule, &start).is_err(), "{rule}");
    }
    let long = format!("FREQ=DAILY;BYDAY={}", vec!["MO"; 2_000].join(","));
    assert!(validate_rule(&long, &start).is_err());
    for rule in [
        "FREQ=YEARLY;BYWEEKNO=1,-1;BYDAY=MO",
        "FREQ=MONTHLY;BYDAY=-1SU;BYSETPOS=1",
    ] {
        assert!(validate_rule(rule, &start).is_ok(), "{rule}");
    }
}

#[test]
fn a_rule_that_never_matches_ends_without_instances() {
    let event = series(
        "20260101T100000Z",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
        "",
    );
    assert!(days(&event).is_empty());
    let monthly = series(
        "20260131T100000Z",
        "FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=31;BYMONTH=2",
        "",
    );
    assert!(days(&monthly).is_empty());
}
