use super::utc;
use crate::error::CalendarError;
use crate::ical::{
    calendar_properties, parse_calendar, serialize_event, MAX_EVENTS, MAX_ICS_BYTES,
};
use crate::model::{EventStatus, PartStat, TimeKind};
use jiff::civil::Date;

fn wrap(body: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Test//EN\r\n{body}END:VCALENDAR\r\n")
}

#[test]
fn zoned_event_keeps_its_zone_and_instant() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:a@x\r\nSUMMARY:Standup\r\n\
         DTSTART;TZID=Europe/Berlin:20260105T090000\r\nDTEND;TZID=Europe/Berlin:20260105T093000\r\n\
         END:VEVENT\r\n",
    );
    let events = parse_calendar(&ics).expect("parse");
    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert!(
        matches!(event.start.kind, TimeKind::Zoned(ref tz) if tz.iana_name() == Some("Europe/Berlin"))
    );
    assert_eq!(event.start.to_utc(), utc("2026-01-05T08:00:00Z"));
    assert_eq!(event.end.to_utc(), utc("2026-01-05T08:30:00Z"));
}

#[test]
fn windows_zone_names_are_mapped() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:w@x\r\nDTSTART;TZID=W. Europe Standard Time:20260705T100000\r\n\
         DURATION:PT1H\r\nEND:VEVENT\r\n",
    );
    let event = &parse_calendar(&ics).expect("parse")[0];
    // Summer time: UTC+2.
    assert_eq!(event.start.to_utc(), utc("2026-07-05T08:00:00Z"));
    assert_eq!(event.end.to_utc(), utc("2026-07-05T09:00:00Z"));
}

#[test]
fn unknown_zone_is_floating_not_a_failure() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:f@x\r\nDTSTART;TZID=Mars/Olympus:20260105T090000\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:g@x\r\nDTSTART:20260105T090000\r\nEND:VEVENT\r\n",
    );
    let events = parse_calendar(&ics).expect("parse");
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|e| e.start.kind == TimeKind::Floating));
}

#[test]
fn utc_instant_and_date_forms() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:u@x\r\nDTSTART:20260105T080000Z\r\nDTEND:20260105T090000Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:d@x\r\nDTSTART;VALUE=DATE:20260110\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:e@x\r\nDTSTART;VALUE=DATE:20260110\r\nDTEND;VALUE=DATE:20260113\r\nEND:VEVENT\r\n",
    );
    let events = parse_calendar(&ics).expect("parse");
    assert_eq!(events[0].start.kind, TimeKind::Utc);
    assert_eq!(events[0].start.to_utc(), utc("2026-01-05T08:00:00Z"));
    // All-day without DTEND lasts one day; DTEND is exclusive.
    assert!(events[1].start.is_date());
    assert_eq!(events[1].end.local.date(), Date::constant(2026, 1, 11));
    assert_eq!(events[2].end.local.date(), Date::constant(2026, 1, 13));
}

#[test]
fn people_alarms_status_and_url() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:p@x\r\nDTSTART:20260105T080000Z\r\nDTEND:20260105T090000Z\r\n\
         STATUS:TENTATIVE\r\nURL:https://meet.example.com/abc\r\n\
         ORGANIZER;CN=\"Boss, The\":mailto:boss@example.com\r\n\
         ATTENDEE;CN=Ann;PARTSTAT=ACCEPTED:mailto:ann@example.com\r\n\
         ATTENDEE;PARTSTAT=DECLINED:MAILTO:bob@example.com\r\n\
         ATTENDEE:mailto:cy@example.com\r\n\
         BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\n\
         BEGIN:VALARM\r\nACTION:AUDIO\r\nTRIGGER;RELATED=END:PT5M\r\nEND:VALARM\r\n\
         BEGIN:VALARM\r\nTRIGGER;VALUE=DATE-TIME:20260105T070000Z\r\nEND:VALARM\r\n\
         END:VEVENT\r\n",
    );
    let event = &parse_calendar(&ics).expect("parse")[0];
    assert_eq!(event.status, EventStatus::Tentative);
    assert_eq!(event.url.as_deref(), Some("https://meet.example.com/abc"));
    let organizer = event.organizer.as_ref().expect("organizer");
    assert_eq!(organizer.email, "boss@example.com");
    assert_eq!(organizer.name.as_deref(), Some("Boss, The"));
    let states: Vec<PartStat> = event.attendees.iter().map(|a| a.partstat).collect();
    assert_eq!(
        states,
        [
            PartStat::Accepted,
            PartStat::Declined,
            PartStat::NeedsAction
        ]
    );
    assert_eq!(event.attendees[1].email, "bob@example.com");
    assert_eq!(event.alarms.len(), 3);
    assert_eq!(event.alarms[0].minutes_before, 15);
    assert!(!event.alarms[0].from_end);
    assert_eq!(event.alarms[1].minutes_before, -5);
    assert!(event.alarms[1].from_end);
    assert_eq!(event.alarms[2].minutes_before, 60);
}

#[test]
fn folded_lines_and_escapes_are_read() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:t@x\r\nDTSTART:20260105T080000Z\r\n\
         SUMMARY:Plan\\, review\\; ship\r\n\
         DESCRIPTION:line one\\nline two \r\n that continues\r\n\
         LOCATION:Room\\\\5\r\nEND:VEVENT\r\n",
    );
    let event = &parse_calendar(&ics).expect("parse")[0];
    assert_eq!(event.summary, "Plan, review; ship");
    assert_eq!(event.description, "line one\nline two that continues");
    assert_eq!(event.location, "Room\\5");
}

#[test]
fn recurrence_data_is_collected_with_overrides_attached() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:r@x\r\nDTSTART;TZID=Europe/Berlin:20260105T090000\r\n\
         DTEND;TZID=Europe/Berlin:20260105T100000\r\nRRULE:FREQ=WEEKLY;COUNT=4\r\n\
         EXDATE;TZID=Europe/Berlin:20260112T090000,20260119T090000\r\n\
         RDATE;TZID=Europe/Berlin:20260106T120000\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:r@x\r\nRECURRENCE-ID;TZID=Europe/Berlin:20260126T090000\r\n\
         DTSTART;TZID=Europe/Berlin:20260126T110000\r\nDTEND;TZID=Europe/Berlin:20260126T120000\r\n\
         SUMMARY:Moved\r\nEND:VEVENT\r\n",
    );
    let events = parse_calendar(&ics).expect("parse");
    assert_eq!(events.len(), 1);
    let master = &events[0];
    assert_eq!(master.rrule.as_deref(), Some("FREQ=WEEKLY;COUNT=4"));
    assert_eq!(master.exdates.len(), 2);
    assert_eq!(master.rdates.len(), 1);
    assert_eq!(master.overrides.len(), 1);
    assert!(master.overrides[0].recurrence_id.is_some());
}

#[test]
fn malformed_input_is_refused_or_skipped() {
    assert_eq!(parse_calendar("hello"), Err(CalendarError::Parse));
    let big = format!("BEGIN:VCALENDAR\r\n{}", "X".repeat(MAX_ICS_BYTES));
    assert_eq!(parse_calendar(&big), Err(CalendarError::TooLarge));
    let ics = wrap(
        "BEGIN:VEVENT\r\nDTSTART:20260105T080000Z\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:nostart\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:bad\r\nDTSTART:garbage\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:ok\r\nDTSTART:20260105T080000Z\r\nDTEND:20260105T070000Z\r\nEND:VEVENT\r\n",
    );
    let events = parse_calendar(&ics).expect("parse");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].uid, "ok");
    // An end before the start collapses to the start.
    assert_eq!(events[0].end, events[0].start);
    // Mismatched nesting.
    let broken = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nEND:VCALENDAR\r\n";
    assert_eq!(parse_calendar(broken), Err(CalendarError::Parse));
}

#[test]
fn event_count_is_bounded() {
    let mut body = String::new();
    for index in 0..=MAX_EVENTS {
        body.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{index}\r\nDTSTART:20260105T080000Z\r\nEND:VEVENT\r\n"
        ));
    }
    assert_eq!(parse_calendar(&wrap(&body)), Err(CalendarError::Limit));
}

#[test]
fn feed_name_and_colour_are_read() {
    let ics = "BEGIN:VCALENDAR\r\nX-WR-CALNAME:Holidays\r\nX-APPLE-CALENDAR-COLOR:#ff8800\r\n\
               BEGIN:VEVENT\r\nX-WR-CALNAME:no\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let (name, color) = calendar_properties(ics);
    assert_eq!(name.as_deref(), Some("Holidays"));
    assert_eq!(color.as_deref(), Some("#FF8800"));
}

#[test]
fn serialization_round_trips() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:rt@x\r\nSUMMARY:Plan\\, ship\r\nDESCRIPTION:a\\nb\r\n\
         DTSTART;TZID=Europe/Berlin:20260105T090000\r\nDTEND;TZID=Europe/Berlin:20260105T100000\r\n\
         RRULE:FREQ=DAILY;COUNT=3\r\nEXDATE;TZID=Europe/Berlin:20260106T090000\r\n\
         ORGANIZER;CN=\"Boss\":mailto:boss@example.com\r\n\
         ATTENDEE;CN=\"Ann\";PARTSTAT=ACCEPTED:mailto:ann@example.com\r\n\
         BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT10M\r\nEND:VALARM\r\nEND:VEVENT\r\n",
    );
    let original = parse_calendar(&ics).expect("parse").remove(0);
    let text = serialize_event(&original, utc("2026-01-01T00:00:00Z"));
    assert!(text.lines().all(|line| line.len() <= 75));
    let again = parse_calendar(&text).expect("reparse").remove(0);
    assert_eq!(again, original);
}

fn zoned_event(zone_start: &str, zone_end: &str) -> crate::model::Event {
    let ics = wrap(&format!(
        "BEGIN:VEVENT\r\nUID:z@x\r\nSUMMARY:Call\r\n\
         DTSTART;TZID={zone_start}:20260105T090000\r\nDTEND;TZID={zone_end}:20260105T100000\r\n\
         END:VEVENT\r\n"
    ));
    parse_calendar(&ics).expect("parse").remove(0)
}

fn components(text: &str) -> Vec<String> {
    text.split("BEGIN:VTIMEZONE\r\n")
        .skip(1)
        .map(|part| {
            part.split("END:VTIMEZONE\r\n")
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

#[test]
fn every_zone_in_use_gets_one_vtimezone_with_its_daylight_rules() {
    let event = zoned_event("Europe/Berlin", "America/New_York");
    let text = serialize_event(&event, utc("2026-01-01T00:00:00Z"));
    let zones = components(&text);
    assert_eq!(zones.len(), 2, "{text}");
    let berlin = zones
        .iter()
        .find(|zone| zone.starts_with("TZID:Europe/Berlin\r\n"))
        .expect("Berlin");
    assert!(berlin.contains("BEGIN:STANDARD\r\n"));
    assert!(berlin.contains("TZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\n"));
    assert!(berlin.contains("TZNAME:CET\r\n"));
    assert!(berlin.contains("RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\r\n"));
    assert!(berlin.contains("BEGIN:DAYLIGHT\r\n"));
    assert!(berlin.contains("TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\n"));
    assert!(berlin.contains("TZNAME:CEST\r\n"));
    assert!(berlin.contains("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\n"));
    assert!(berlin.contains("DTSTART:20260329T020000\r\n"));
    let york = zones
        .iter()
        .find(|zone| zone.starts_with("TZID:America/New_York\r\n"))
        .expect("New York");
    assert!(york.contains("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\n"));
    assert!(york.contains("RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\n"));
    assert!(york.contains("TZOFFSETFROM:-0500\r\nTZOFFSETTO:-0400\r\n"));
    // The components come before the event and the text still round-trips.
    assert!(text.find("BEGIN:VTIMEZONE").unwrap() < text.find("BEGIN:VEVENT").unwrap());
    assert!(text.lines().all(|line| line.len() <= 75));
    let again = parse_calendar(&text).expect("reparse").remove(0);
    assert_eq!(again, event);
}

#[test]
fn one_zone_is_described_once_and_zones_without_daylight_saving_are_fixed() {
    let text = serialize_event(
        &zoned_event("Europe/Berlin", "Europe/Berlin"),
        utc("2026-01-01T00:00:00Z"),
    );
    assert_eq!(components(&text).len(), 1);

    let text = serialize_event(
        &zoned_event("Asia/Kolkata", "Asia/Kolkata"),
        utc("2026-01-01T00:00:00Z"),
    );
    let zones = components(&text);
    assert_eq!(zones.len(), 1);
    assert!(zones[0].contains("BEGIN:STANDARD\r\n"));
    assert!(zones[0].contains("TZOFFSETFROM:+0530\r\nTZOFFSETTO:+0530\r\n"));
    assert!(!zones[0].contains("RRULE") && !zones[0].contains("DAYLIGHT"));
}

#[test]
fn utc_floating_and_date_events_need_no_vtimezone() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:u@x\r\nDTSTART:20260105T090000Z\r\nDTEND:20260105T100000Z\r\n\
         END:VEVENT\r\n",
    );
    let event = parse_calendar(&ics).expect("parse").remove(0);
    assert!(!serialize_event(&event, utc("2026-01-01T00:00:00Z")).contains("VTIMEZONE"));
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:d@x\r\nDTSTART;VALUE=DATE:20260105\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:f@x\r\nDTSTART:20260105T090000\r\nEND:VEVENT\r\n",
    );
    for event in parse_calendar(&ics).expect("parse") {
        assert!(!serialize_event(&event, utc("2026-01-01T00:00:00Z")).contains("VTIMEZONE"));
    }
}

#[test]
fn zones_used_only_by_exceptions_and_overrides_are_described_too() {
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:s@x\r\nSUMMARY:Series\r\n\
         DTSTART;TZID=Europe/Berlin:20260105T090000\r\nDTEND;TZID=Europe/Berlin:20260105T100000\r\n\
         RRULE:FREQ=DAILY;COUNT=4\r\nEXDATE;TZID=Europe/Berlin:20260106T090000\r\nEND:VEVENT\r\n\
         BEGIN:VEVENT\r\nUID:s@x\r\nSUMMARY:Moved\r\nRECURRENCE-ID;TZID=Europe/Berlin:20260107T090000\r\n\
         DTSTART;TZID=Asia/Tokyo:20260107T180000\r\nDTEND;TZID=Asia/Tokyo:20260107T190000\r\n\
         END:VEVENT\r\n",
    );
    let master = parse_calendar(&ics).expect("parse").remove(0);
    assert_eq!(master.overrides.len(), 1);
    let text = serialize_event(&master, utc("2026-01-01T00:00:00Z"));
    let names: Vec<String> = components(&text)
        .iter()
        .map(|zone| zone.lines().next().unwrap_or("").to_owned())
        .collect();
    assert_eq!(names, ["TZID:Asia/Tokyo", "TZID:Europe/Berlin"]);
    assert_eq!(text.matches("BEGIN:VEVENT").count(), 2);
    assert!(text.contains("RECURRENCE-ID;TZID=Europe/Berlin:20260107T090000"));
    assert!(text.contains("EXDATE;TZID=Europe/Berlin:20260106T090000"));
    let again = parse_calendar(&text).expect("reparse").remove(0);
    assert_eq!(again, master);
}

#[test]
fn bounds_cover_the_whole_series_or_none_when_it_never_ends() {
    use crate::ical::bounds;
    let one = parse_calendar(&wrap(
        "BEGIN:VEVENT\r\nUID:a@x\r\nDTSTART:20260105T090000Z\r\nDTEND:20260105T100000Z\r\nEND:VEVENT\r\n",
    ))
    .expect("parse");
    assert_eq!(
        bounds(&one),
        Some((
            utc("2026-01-05T09:00:00Z"),
            Some(utc("2026-01-05T10:00:00Z"))
        ))
    );
    let counted = parse_calendar(&wrap(
        "BEGIN:VEVENT\r\nUID:b@x\r\nDTSTART:20260105T090000Z\r\nDTEND:20260105T100000Z\r\n\
         RRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\n",
    ))
    .expect("parse");
    assert_eq!(
        bounds(&counted),
        Some((
            utc("2026-01-05T09:00:00Z"),
            Some(utc("2026-01-07T10:00:00Z"))
        ))
    );
    let open = parse_calendar(&wrap(
        "BEGIN:VEVENT\r\nUID:c@x\r\nDTSTART:20260105T090000Z\r\nDTEND:20260105T100000Z\r\n\
         RRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\n",
    ))
    .expect("parse");
    assert_eq!(bounds(&open), Some((utc("2026-01-05T09:00:00Z"), None)));
    assert_eq!(bounds(&[]), None);
}

#[test]
fn a_zone_description_covers_the_years_in_use_and_reaches_the_present() {
    use crate::vtimezone::component_span;
    use jiff::tz::TimeZone;
    let tz = |name: &str| TimeZone::get(name).unwrap();
    let text = |name: &str, first, last| component_span(&tz(name), first, last).join("\n");
    // US rules changed in 2007: the earlier years are dated, the yearly rule
    // starts in 2007 and so covers every later instance.
    let york = text("America/New_York", 2005, 2026);
    assert!(york.contains("DTSTART:20050403T020000"), "{york}");
    assert!(york.contains("DTSTART:20061029T020000"), "{york}");
    assert!(york.contains("DTSTART:20070311T020000"), "{york}");
    assert!(
        york.contains("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU"),
        "{york}"
    );
    assert!(
        york.contains("RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU"),
        "{york}"
    );
    assert_eq!(york.matches("RRULE").count(), 2);
    // Berlin has not changed since 1996: one pair of rules from the first year.
    let berlin = text("Europe/Berlin", 2010, 2026);
    assert!(berlin.contains("DTSTART:20100328T020000"), "{berlin}");
    assert_eq!(berlin.matches("BEGIN:DAYLIGHT").count(), 1);
    assert_eq!(berlin.matches("BEGIN:STANDARD").count(), 1);
    // A single year is described as before; a start after `last` is clamped.
    assert_eq!(
        text("Europe/Berlin", 2026, 2026),
        text("Europe/Berlin", 2030, 2026)
    );
    // A zone without daylight saving is one fixed observance.
    let tokyo = text("Asia/Tokyo", 2020, 2026);
    assert_eq!(tokyo.matches("BEGIN:STANDARD").count(), 1, "{tokyo}");
    assert!(!tokyo.contains("RRULE"));
    // The span is bounded.
    let long = text("America/Sao_Paulo", 1970, 2026);
    assert!(long.matches("BEGIN:").count() < 200);
}

#[test]
fn a_series_that_began_before_a_rule_change_gets_a_zone_that_reaches_today() {
    use jiff::tz::TimeZone;
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:old@x\r\nSUMMARY:Old series\r\n\
         DTSTART;TZID=America/New_York:20050110T090000\r\nDTEND;TZID=America/New_York:20050110T100000\r\n\
         RRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\n",
    );
    let event = parse_calendar(&ics).expect("parse").remove(0);
    let stamp = Date::constant(2026, 1, 10)
        .at(0, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap()
        .timestamp();
    let text = serialize_event(&event, stamp);
    assert!(text.contains("DTSTART:20070311T020000"), "{text}");
    assert!(
        text.contains("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU"),
        "{text}"
    );
}

// -- floating and unknown zones -------------------------------------------------

#[test]
fn a_floating_time_is_the_viewers_wall_clock_not_utc() {
    use crate::model::with_floating_zone;
    use crate::recur::expand;
    use jiff::tz::TimeZone;
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:f@x\r\nSUMMARY:Late\r\nDTSTART:20260111T233000\r\nDTEND:20260112T003000\r\n\
         END:VEVENT\r\n",
    );
    let event = parse_calendar(&ics).expect("parse").remove(0);
    assert_eq!(event.start.kind, TimeKind::Floating);
    with_floating_zone(TimeZone::get("Europe/Berlin").unwrap(), || {
        assert_eq!(event.start.to_utc(), utc("2026-01-11T22:30:00Z"));
        // Visible on the 11th in Berlin (22:30Z), though 23:30 UTC would also be.
        let day = |from: &str, to: &str| expand(&event, utc(from), utc(to), 10).occurrences.len();
        assert_eq!(day("2026-01-11T00:00:00Z", "2026-01-11T23:00:00Z"), 1);
        // It ends 23:30 UTC; read as UTC it would still be running at 23:45.
        assert_eq!(day("2026-01-11T23:00:00Z", "2026-01-12T12:00:00Z"), 1);
        assert_eq!(day("2026-01-11T23:45:00Z", "2026-01-12T12:00:00Z"), 0);
    });
    with_floating_zone(TimeZone::get("America/New_York").unwrap(), || {
        assert_eq!(event.start.to_utc(), utc("2026-01-12T04:30:00Z"));
    });
}

#[test]
fn floating_times_follow_daylight_saving_in_the_local_zone() {
    use crate::model::{with_floating_zone, EventTime};
    use crate::recur::expand;
    use jiff::civil::DateTime;
    use jiff::tz::TimeZone;
    let floating = |text: &str| EventTime {
        kind: TimeKind::Floating,
        local: DateTime::strptime("%Y-%m-%dT%H:%M:%S", text).expect("time"),
    };
    with_floating_zone(TimeZone::get("Europe/Berlin").unwrap(), || {
        // Winter and summer offsets.
        assert_eq!(
            floating("2026-01-15T09:00:00").to_utc(),
            utc("2026-01-15T08:00:00Z")
        );
        assert_eq!(
            floating("2026-07-15T09:00:00").to_utc(),
            utc("2026-07-15T07:00:00Z")
        );
        // The skipped hour moves forward; the repeated hour is read once, first.
        assert_eq!(
            floating("2026-03-29T02:30:00").to_utc(),
            utc("2026-03-29T01:30:00Z")
        );
        assert_eq!(
            floating("2026-10-25T02:30:00").to_utc(),
            utc("2026-10-25T00:30:00Z")
        );
        // A daily floating series keeps 09:00 on the wall across the change.
        let ics = wrap(
            "BEGIN:VEVENT\r\nUID:d@x\r\nSUMMARY:Daily\r\nDTSTART:20260326T090000\r\nDTEND:20260326T093000\r\n\
             RRULE:FREQ=DAILY;COUNT=6\r\nEND:VEVENT\r\n",
        );
        let event = parse_calendar(&ics).expect("parse").remove(0);
        let mut starts: Vec<_> = expand(
            &event,
            utc("2026-03-25T00:00:00Z"),
            utc("2026-04-05T00:00:00Z"),
            20,
        )
        .occurrences
        .iter()
        .map(|o| o.start.to_utc())
        .collect();
        starts.sort();
        assert_eq!(starts.len(), 6);
        assert_eq!(starts[0], utc("2026-03-26T08:00:00Z"));
        assert_eq!(starts[2], utc("2026-03-28T08:00:00Z"));
        assert_eq!(starts[3], utc("2026-03-29T07:00:00Z"));
        assert_eq!(starts[5], utc("2026-03-31T07:00:00Z"));
    });
}

#[test]
fn unknown_zone_names_are_mapped_or_read_as_local() {
    use crate::tz::resolve;
    use jiff::tz::TimeZone;
    let tz = |name: &str| TimeZone::get(name).ok();
    // Windows names beyond the common ones, and a custom offset name.
    assert_eq!(resolve("Mexico Standard Time"), tz("America/Mexico_City"));
    assert_eq!(resolve("Tasmania Standard Time"), tz("Australia/Hobart"));
    assert_eq!(
        resolve("(UTC+01:00) Amsterdam, Berlin, Rome"),
        tz("Etc/GMT-1")
    );
    assert_eq!(resolve("UTC-05:00"), tz("Etc/GMT+5"));
    assert_eq!(resolve("GMT+2"), tz("Etc/GMT-2"));
    assert_eq!(resolve("(UTC+05:30) Chennai"), None);
    assert_eq!(resolve("Customized Time Zone"), None);
    assert_eq!(resolve("UTC+13:00"), None);
    // An event in a zone nobody knows is floating, so it is local time.
    let ics = wrap(
        "BEGIN:VEVENT\r\nUID:u@x\r\nSUMMARY:Odd\r\nDTSTART;TZID=Customized Time Zone:20260115T090000\r\n\
         DTEND;TZID=Customized Time Zone:20260115T100000\r\nEND:VEVENT\r\n",
    );
    let event = parse_calendar(&ics).expect("parse").remove(0);
    assert_eq!(event.start.kind, TimeKind::Floating);
    crate::model::with_floating_zone(TimeZone::get("Europe/Berlin").unwrap(), || {
        assert_eq!(event.start.to_utc(), utc("2026-01-15T08:00:00Z"));
    });
}
