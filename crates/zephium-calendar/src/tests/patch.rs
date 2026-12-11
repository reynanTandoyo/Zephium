//! R2-B2: writing an event back keeps every line the model does not own.
//! Rich Outlook, Google and Thunderbird resources go through edit, move,
//! occurrence edit and invitation answer; each unmodelled line must survive.

use super::service::{draft, harness, signed_in_on};
use super::{response, utc};
use crate::api::CalendarEventDraftV1;
use crate::http::Method;
use crate::ical::{
    parse_calendar, serialize_event_from_itip, serialize_event_over,
    serialize_event_over_itip_instance,
};
use crate::invite::{self, DeclineMode, Response};

const OUTLOOK: &str = "BEGIN:VCALENDAR
PRODID:Microsoft Exchange Server 2010
VERSION:2.0
BEGIN:VTIMEZONE
TZID:W. Europe Standard Time
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
UID:out@x
DTSTAMP:20260101T000000Z
SUMMARY:Planning
DTSTART;TZID=W. Europe Standard Time:20260112T090000
DTEND;TZID=W. Europe Standard Time:20260112T100000
CLASS:PRIVATE
TRANSP:TRANSPARENT
CATEGORIES:Blue category,Red category
X-MICROSOFT-CDO-BUSYSTATUS:FREE
X-MICROSOFT-CDO-IMPORTANCE:2
ATTACH;FMTTYPE=application/pdf:https://files.example/agenda.pdf
ORGANIZER;CN=Bob Boss:MAILTO:bob@corp.example
ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION;RSVP=TRUE;CUTYPE=INDIVIDUAL;CN=Ann Smith;SCHEDULE-STATUS=1.2:MAILTO:ann@example.com
ATTENDEE;ROLE=OPT-PARTICIPANT;CUTYPE=RESOURCE;CN=Room 4:mailto:room4@corp.example
SEQUENCE:0
BEGIN:VALARM
ACTION:EMAIL
TRIGGER:-PT30M
SUMMARY:Mail reminder
DESCRIPTION:Mail me
ATTENDEE:mailto:ann@example.com
END:VALARM
BEGIN:VALARM
ACTION:DISPLAY
TRIGGER;RELATED=END:PT0S
DESCRIPTION:End reminder
END:VALARM
END:VEVENT
END:VCALENDAR
";

const GOOGLE: &str = "BEGIN:VCALENDAR
PRODID:-//Google Inc//Google Calendar 70.9054//EN
VERSION:2.0
CALSCALE:GREGORIAN
BEGIN:VEVENT
DTSTART:20260121T090000Z
DTEND:20260121T093000Z
DTSTAMP:20260110T080000Z
ORGANIZER;CN=Dana:mailto:dana@gmail.example
UID:gcal123@google.com
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION;RSVP=TRUE;CN=ann@example.com;X-NUM-GUESTS=0:mailto:ann@example.com
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED;RSVP=TRUE;CN=Dana;X-NUM-GUESTS=0:mailto:dana@gmail.example
CREATED:20260101T000000Z
DESCRIPTION:Join at https://meet.example/abc
GEO:52.52;13.405
LAST-MODIFIED:20260110T080000Z
LOCATION:Berlin
SEQUENCE:0
STATUS:CONFIRMED
SUMMARY:Sync
TRANSP:OPAQUE
CONFERENCE;VALUE=URI;FEATURE=VIDEO:https://meet.example/abc
X-GOOGLE-CONFERENCE:https://meet.example/abc
ATTACH;FILENAME=notes.txt:https://files.example/notes.txt
BEGIN:VALARM
ACTION:EMAIL
TRIGGER:-P1D
DESCRIPTION:Mail me
SUMMARY:Reminder
ATTENDEE:mailto:ann@example.com
END:VALARM
BEGIN:VALARM
ACTION:DISPLAY
TRIGGER:-PT10M
DESCRIPTION:This is an event reminder
END:VALARM
END:VEVENT
END:VCALENDAR
";

const THUNDERBIRD: &str = "BEGIN:VCALENDAR
PRODID:-//Mozilla.org/NONSGML Mozilla Calendar V1.1//EN
VERSION:2.0
X-WR-CALNAME:Team
BEGIN:VTIMEZONE
TZID:Europe/Berlin
BEGIN:STANDARD
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
TZNAME:CET
DTSTART:19701025T030000
RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
TZNAME:CEST
DTSTART:19700329T020000
RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
UID:tb@x
DTSTAMP:20260101T000000Z
SUMMARY:Standup
DTSTART;TZID=Europe/Berlin:20260112T090000
DTEND;TZID=Europe/Berlin:20260112T091500
RRULE:FREQ=DAILY;COUNT=5
EXDATE;TZID=Europe/Berlin:20260113T090000
CATEGORIES:Work
TRANSP:OPAQUE
X-MOZ-GENERATION:3
X-MOZ-SNOOZE-TIME-1768200000000000:20260112T080000Z
SEQUENCE:2
BEGIN:VALARM
ACTION:AUDIO
TRIGGER:-PT5M
X-MOZ-LASTACK:20260111T000000Z
END:VALARM
END:VEVENT
BEGIN:VEVENT
UID:tb@x
RECURRENCE-ID;TZID=Europe/Berlin:20260114T090000
DTSTAMP:20260101T000000Z
SUMMARY:Standup (moved)
DTSTART;TZID=Europe/Berlin:20260114T100000
DTEND;TZID=Europe/Berlin:20260114T101500
X-MOZ-OVERRIDE:keep-me
CLASS:CONFIDENTIAL
SEQUENCE:2
END:VEVENT
END:VCALENDAR
";

/// The logical (unfolded) lines of a document.
fn lines(text: &str) -> Vec<String> {
    text.replace("\r\n ", "")
        .replace('\r', "")
        .split('\n')
        .map(|line| line.trim_end().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

/// Every line of `original` is still in `output`, except those starting with
/// one of `changed` (properties the edit meant to change).
fn assert_kept(original: &str, output: &str, changed: &[&str]) {
    let written = lines(output);
    for line in lines(original) {
        if changed.iter().any(|prefix| line.starts_with(prefix)) {
            continue;
        }
        assert!(
            written.contains(&line),
            "line lost: {line}\n--- output ---\n{output}"
        );
    }
}

/// A draft that restates `event` with a new summary.
fn restate(text: &str, summary: &str) -> CalendarEventDraftV1 {
    let event = &parse_calendar(text).expect("parses")[0];
    let local = |time: &crate::model::EventTime| {
        let text = time.local.strftime("%Y-%m-%dT%H:%M:%S").to_string();
        if time.kind == crate::model::TimeKind::Utc {
            format!("{text}Z")
        } else {
            text
        }
    };
    CalendarEventDraftV1 {
        summary: summary.to_owned(),
        description: event.description.clone(),
        location: event.location.clone(),
        start: local(&event.start),
        end: local(&event.end),
        all_day: false,
        tzid: match &event.start.kind {
            crate::model::TimeKind::Zoned(zone) => {
                Some(zone.iana_name().unwrap_or("UTC").to_owned())
            }
            _ => None,
        },
        rrule: event.rrule.clone(),
        reminders: event
            .alarms
            .iter()
            .filter(|alarm| !alarm.from_end)
            .map(|alarm| u32::try_from(alarm.minutes_before).expect("small"))
            .collect(),
        url: event.url.clone(),
        online_meeting: None,
        kind: None,
        attendees: None,
        recurrence: None,
    }
}

fn stamp() -> jiff::Timestamp {
    utc("2026-01-10T12:00:00Z")
}

#[test]
fn an_edit_keeps_every_unmodelled_line_of_each_vendor_resource() {
    for (text, summary_line) in [
        (OUTLOOK, "SUMMARY:Planning"),
        (GOOGLE, "SUMMARY:Sync"),
        (THUNDERBIRD, "SUMMARY:Standup"),
    ] {
        let base = &parse_calendar(text).expect("parses")[0];
        let draft = restate(text, "Renamed");
        let updated = crate::api::apply_draft(&base.uid, &draft, Some(base)).expect("applies");
        let out = serialize_event_over(&updated, stamp(), Some(text));
        assert_kept(text, &out, &["DTSTAMP", "SEQUENCE", summary_line]);
        assert!(out.contains("SUMMARY:Renamed"), "{out}");
        assert!(lines(&out).contains(&format!("SEQUENCE:{}", base.sequence + 1)));
        assert!(out.contains("DTSTAMP:20260110T120000Z"));
        // Unchanged times keep the vendor's own zone name and VTIMEZONE.
        let reread = parse_calendar(&out).expect("reads back");
        assert_eq!(reread[0].summary, "Renamed");
        assert_eq!(reread[0].start, base.start);
        assert_eq!(reread[0].end, base.end);
    }
}

#[test]
fn a_move_replaces_the_times_and_keeps_everything_else() {
    let base = &parse_calendar(OUTLOOK).expect("parses")[0];
    let mut draft = restate(OUTLOOK, "Planning");
    draft.start = "2026-01-14T10:00:00".to_owned();
    draft.end = "2026-01-14T11:30:00".to_owned();
    let moved = crate::api::apply_draft(&base.uid, &draft, Some(base)).expect("applies");
    let out = serialize_event_over(&moved, stamp(), Some(OUTLOOK));
    assert_kept(
        OUTLOOK,
        &out,
        &[
            "DTSTAMP",
            "SEQUENCE",
            "DTSTART;TZID=W. Europe Standard Time:20260112",
            "DTEND;TZID=W. Europe",
        ],
    );
    let written = lines(&out);
    assert!(written.contains(&"DTSTART;TZID=Europe/Berlin:20260114T100000".to_owned()));
    assert!(written.contains(&"DTEND;TZID=Europe/Berlin:20260114T113000".to_owned()));
    // The vendor's zone stays, and the new zone is described for the server.
    assert!(out.contains("TZID:W. Europe Standard Time"));
    assert!(out.contains("TZID:Europe/Berlin"));
    let reread = parse_calendar(&out).expect("reads back");
    assert_eq!(reread[0].start.to_utc(), utc("2026-01-14T09:00:00Z"));
}

#[test]
fn reminders_are_kept_as_they_are_and_only_new_ones_are_added_or_removed() {
    let base = &parse_calendar(OUTLOOK).expect("parses")[0];
    // The editor shows the 30-minute EMAIL alarm; adding a 10-minute one
    // keeps the EMAIL alarm and the end-relative alarm unchanged.
    let mut draft = restate(OUTLOOK, "Planning");
    draft.reminders = vec![30, 10];
    let event = crate::api::apply_draft(&base.uid, &draft, Some(base)).expect("applies");
    let out = serialize_event_over(&event, stamp(), Some(OUTLOOK));
    assert_kept(OUTLOOK, &out, &["DTSTAMP", "SEQUENCE"]);
    assert!(out.contains("TRIGGER:-PT10M"));
    // Removing the 30-minute reminder drops that alarm only.
    draft.reminders = Vec::new();
    let event = crate::api::apply_draft(&base.uid, &draft, Some(base)).expect("applies");
    let out = serialize_event_over(&event, stamp(), Some(OUTLOOK));
    assert!(!out.contains("Mail reminder"));
    assert!(out.contains("TRIGGER;RELATED=END:PT0S"));
}

#[test]
fn attendee_changes_patch_only_the_changed_parameters() {
    let mut event = parse_calendar(GOOGLE).expect("parses").remove(0);
    event.attendees[0].partstat = crate::model::PartStat::Accepted;
    event.attendees.remove(1);
    event.attendees.push(crate::model::Person {
        email: "new@example.org".to_owned(),
        name: Some("New".to_owned()),
        partstat: crate::model::PartStat::NeedsAction,
    });
    let out = serialize_event_over(&event, stamp(), Some(GOOGLE));
    let written = lines(&out);
    let ann = written
        .iter()
        .find(|line| line.ends_with(":mailto:ann@example.com") && line.starts_with("ATTENDEE"))
        .expect("ann");
    for part in [
        "PARTSTAT=ACCEPTED",
        "CUTYPE=INDIVIDUAL",
        "ROLE=REQ-PARTICIPANT",
        "RSVP=TRUE",
        "X-NUM-GUESTS=0",
    ] {
        assert!(ann.contains(part), "{ann}");
    }
    assert!(!written
        .iter()
        .any(|l| l.starts_with("ATTENDEE") && l.contains("dana@gmail.example")));
    assert!(written
        .iter()
        .any(|l| l.starts_with("ATTENDEE") && l.ends_with(":mailto:new@example.org")));
    // Everything else, including the organizer's own line and both alarms.
    assert_kept(
        GOOGLE,
        &out,
        &[
            "DTSTAMP",
            "ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
            "ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED",
        ],
    );
}

#[test]
fn an_unreadable_original_falls_back_to_writing_the_model() {
    let event = parse_calendar(OUTLOOK).expect("parses").remove(0);
    for original in [
        None,
        Some("not a calendar"),
        Some("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:other\nEND:VEVENT\nEND:VCALENDAR\n"),
    ] {
        let out = serialize_event_over(&event, stamp(), original);
        assert!(
            out.contains("UID:out@x") && out.contains("BEGIN:VCALENDAR"),
            "{out}"
        );
        assert_eq!(parse_calendar(&out).expect("reads")[0].summary, "Planning");
    }
}

fn report(data: &str) -> String {
    super::caldav::multistatus(&format!(
        "<d:response><d:href>/dav/calendars/ann/work/one.ics</d:href><d:propstat><d:prop>\
         <d:getetag>\"e1\"</d:getetag><c:calendar-data>{data}</c:calendar-data>\
         </d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
    ))
}

fn last_put(h: &super::service::Harness) -> String {
    let puts: Vec<_> = h
        .fake
        .requests()
        .into_iter()
        .filter(|r| r.method == Method::Put)
        .collect();
    String::from_utf8_lossy(&puts.last().expect("a PUT").body).into_owned()
}

#[tokio::test]
async fn update_event_over_a_server_copy_keeps_its_lines() {
    let h = signed_in_on(harness(), report(OUTLOOK)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    let mut edit = restate(OUTLOOK, "Planning (final)");
    edit.location = "Room 9".to_owned();
    h.service
        .update_event(&work, "out@x", &edit)
        .await
        .expect("updated");
    let body = last_put(&h);
    assert_kept(OUTLOOK, &body, &["DTSTAMP", "SEQUENCE", "SUMMARY:Planning"]);
    assert!(body.contains("SUMMARY:Planning (final)") && body.contains("LOCATION:Room 9"));
    // A second edit patches the text the first one stored.
    let mut again = restate(&body, "Planning (final 2)");
    again.location = "Room 9".to_owned();
    h.service
        .update_event(&work, "out@x", &again)
        .await
        .expect("updated again");
    let body = last_put(&h);
    assert!(body.contains("CATEGORIES:Blue category,Red category"));
    assert!(body.contains("SUMMARY:Planning (final 2)"));
}

#[tokio::test]
async fn occurrence_edits_keep_the_series_and_its_exceptions_intact() {
    let h = signed_in_on(harness(), report(THUNDERBIRD)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );

    // A new exception for the 15th.
    let mut new_one = draft("Standup (late)");
    new_one.location = String::new();
    new_one.start = "2026-01-15T09:30:00".to_owned();
    new_one.end = "2026-01-15T09:45:00".to_owned();
    new_one.reminders = vec![5];
    h.service
        .update_occurrence(&work, "tb@x", "2026-01-15T09:00:00", &new_one)
        .await
        .expect("new exception");
    let body = last_put(&h);
    assert_kept(THUNDERBIRD, &body, &["DTSTAMP", "SEQUENCE"]);
    assert!(body.contains("RECURRENCE-ID;TZID=Europe/Berlin:20260115T090000"));
    assert!(body.contains("SUMMARY:Standup (late)"));

    // Editing the existing exception keeps its own unmodelled lines.
    let mut again = draft("Standup (moved again)");
    again.location = String::new();
    again.start = "2026-01-14T10:00:00".to_owned();
    again.end = "2026-01-14T10:15:00".to_owned();
    again.reminders = vec![5];
    h.service
        .update_occurrence(&work, "tb@x", "2026-01-14T09:00:00", &again)
        .await
        .expect("edited exception");
    let body = last_put(&h);
    for kept in [
        "X-MOZ-OVERRIDE:keep-me",
        "CLASS:CONFIDENTIAL",
        "X-MOZ-GENERATION:3",
        "CATEGORIES:Work",
        "EXDATE;TZID=Europe/Berlin:20260113T090000",
        "X-MOZ-LASTACK:20260111T000000Z",
    ] {
        assert!(lines(&body).contains(&kept.to_owned()), "{kept}\n{body}");
    }
    assert!(body.contains("SUMMARY:Standup (moved again)"));
    assert!(!body.contains("SUMMARY:Standup (moved)"));

    // Deleting an occurrence adds an EXDATE and keeps the rest.
    h.service
        .delete_occurrence(&work, "tb@x", "2026-01-16T09:00:00")
        .await
        .expect("deleted");
    let body = last_put(&h);
    assert!(body.contains("EXDATE;TZID=Europe/Berlin:20260116T090000"));
    assert!(body.contains("X-MOZ-GENERATION:3") && body.contains("CLASS:CONFIDENTIAL"));
}

fn itip(text: &str, method: &str) -> invite::Invitation {
    let text = text.replacen(
        "VERSION:2.0\n",
        &format!("VERSION:2.0\nMETHOD:{method}\n"),
        1,
    );
    invite::parse(text.replace('\n', "\r\n").as_bytes()).expect("parses")
}

#[tokio::test]
async fn answering_an_invitation_stores_every_line_the_organizer_sent() {
    for (text, own) in [(OUTLOOK, "ann@example.com"), (GOOGLE, "ann@example.com")] {
        let h = signed_in_on(
            harness(),
            report("BEGIN:VCALENDAR\nVERSION:2.0\nEND:VCALENDAR\n"),
        )
        .await;
        h.service.sync_all().await;
        let work = h.service.calendars()[0].id.clone();
        h.fake.route(
            Method::Put,
            "*",
            "",
            response(201, &[("etag", "\"i1\"")], ""),
        );
        let inv = itip(text, "REQUEST");
        h.service
            .respond_invitation(
                &inv,
                &[own.to_owned()],
                Response::Accept,
                Some(&work),
                DeclineMode::Remove,
            )
            .await
            .expect("responds");
        let body = last_put(&h);
        assert!(!body.contains("METHOD:"), "{body}");
        assert_kept(
            text,
            &body,
            &[
                "DTSTAMP",
                "ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
                "ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
            ],
        );
        let mine = lines(&body)
            .into_iter()
            .find(|line| {
                line.starts_with("ATTENDEE")
                    && line
                        .to_ascii_lowercase()
                        .ends_with(":mailto:ann@example.com")
                    && !line.contains("PARTSTAT=NEEDS")
                    && line.contains("RSVP")
            })
            .expect("the user's attendee line");
        assert!(mine.contains("PARTSTAT=ACCEPTED"), "{mine}");
        assert!(mine.contains("RSVP=TRUE"), "{mine}");
    }
}

#[tokio::test]
async fn answering_over_a_stored_copy_keeps_the_users_own_lines() {
    let stored = OUTLOOK.replace(
        "X-MICROSOFT-CDO-IMPORTANCE:2",
        "X-MICROSOFT-CDO-IMPORTANCE:2\nX-MY-NOTE:local",
    );
    let h = signed_in_on(harness(), report(&stored)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    let inv = itip(OUTLOOK, "REQUEST");
    h.service
        .respond_invitation(
            &inv,
            &["ann@example.com".to_owned()],
            Response::Tentative,
            Some(&work),
            DeclineMode::Remove,
        )
        .await
        .expect("responds");
    let body = last_put(&h);
    assert_kept(
        &stored,
        &body,
        &[
            "DTSTAMP",
            "ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
        ],
    );
    assert!(body.contains("PARTSTAT=TENTATIVE"));
}

#[test]
fn the_text_reader_never_exceeds_its_limit() {
    let description = format!("{}é{}", "x".repeat(99_999), "y".repeat(50_000));
    let text = format!(
        "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:long@x\n\
         DTSTART;TZID=Europe/Berlin:20260112T090000\n\
         DTEND;TZID=Europe/Berlin:20260112T100000\n\
         SUMMARY:Long\nDESCRIPTION:{description}\nEND:VEVENT\nEND:VCALENDAR\n"
    );
    let parsed = parse_calendar(&text).expect("parses");
    assert!(parsed[0].description.len() <= 100_000);
}

#[tokio::test]
async fn editing_another_field_keeps_a_description_longer_than_the_model_cap() {
    let description = format!("{}é{}", "x".repeat(99_999), "y".repeat(50_000));
    let text = format!(
        "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:long@x\n\
         DTSTART;TZID=Europe/Berlin:20260112T090000\n\
         DTEND;TZID=Europe/Berlin:20260112T100000\n\
         SUMMARY:Long\nDESCRIPTION:{description}\nEND:VEVENT\nEND:VCALENDAR\n"
    );
    let parsed = parse_calendar(&text).expect("parses");
    assert!(parsed[0].description.len() <= 100_000);

    let h = signed_in_on(harness(), report(&text)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    h.service
        .update_event(&work, "long@x", &restate(&text, "Long (renamed)"))
        .await
        .expect("updates with long description");
    let body = last_put(&h);
    let put_lines = lines(&body);
    assert!(
        put_lines.contains(&format!("DESCRIPTION:{description}")),
        "long description was not preserved"
    );
    assert!(
        put_lines.contains(&"SUMMARY:Long (renamed)".to_owned()),
        "summary was not updated"
    );
}

const OUTLOOK_INSTANCE: &str = "BEGIN:VCALENDAR
PRODID:Microsoft Exchange Server 2010
VERSION:2.0
BEGIN:VTIMEZONE
TZID:W. Europe Standard Time
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
BEGIN:VEVENT
UID:out@x
RECURRENCE-ID;TZID=W. Europe Standard Time:20260119T090000
DTSTAMP:20260115T000000Z
SUMMARY:Planning (moved)
DTSTART;TZID=W. Europe Standard Time:20260119T110000
DTEND;TZID=W. Europe Standard Time:20260119T120000
CLASS:PUBLIC
X-MICROSOFT-CDO-BUSYSTATUS:BUSY
X-MICROSOFT-SKYPETEAMSMEETINGURL:https://teams.example/l/meetup/1
ORGANIZER;CN=Bob Boss:MAILTO:bob@corp.example
ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION;RSVP=TRUE;CN=Ann Smith:MAILTO:ann@example.com
SEQUENCE:1
END:VEVENT
END:VCALENDAR
";

fn outlook_series() -> String {
    OUTLOOK.replace("SEQUENCE:0\n", "SEQUENCE:0\nRRULE:FREQ=WEEKLY;COUNT=4\n")
}

#[test]
fn an_outlook_instance_update_keeps_every_line_of_the_override() {
    let inv = itip(OUTLOOK_INSTANCE, "REQUEST");
    let master = parse_calendar(&outlook_series()).expect("parses").remove(0);
    let event = invite::event_to_store(
        &inv,
        Some(&master),
        &["ann@example.com".to_owned()],
        Response::Accept,
    )
    .expect("event");
    let out = serialize_event_over_itip_instance(
        &event,
        stamp(),
        &outlook_series(),
        &inv.source,
        inv.recurrence_id.as_ref().expect("instance"),
    );
    assert_kept(
        OUTLOOK_INSTANCE,
        &out,
        &[
            "DTSTAMP",
            "ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
        ],
    );
    assert_kept(&outlook_series(), &out, &["DTSTAMP"]);
    assert!(out.contains("PARTSTAT=ACCEPTED"), "{out}");
    let reread = parse_calendar(&out).expect("parses");
    assert_eq!(reread.len(), 1);
    assert_eq!(reread[0].overrides.len(), 1);
}

#[test]
fn an_instance_update_replaces_a_stored_override_with_the_message_component() {
    let old_override = "BEGIN:VEVENT\nUID:out@x\n\
        RECURRENCE-ID;TZID=W. Europe Standard Time:20260119T090000\n\
        DTSTAMP:20260110T000000Z\nSUMMARY:Old override\n\
        DTSTART;TZID=W. Europe Standard Time:20260119T090000\n\
        DTEND;TZID=W. Europe Standard Time:20260119T100000\n\
        X-OLD:1\nEND:VEVENT\n";
    let stored = outlook_series().replace("END:VCALENDAR", &format!("{old_override}END:VCALENDAR"));
    let inv = itip(OUTLOOK_INSTANCE, "REQUEST");
    let master = parse_calendar(&stored).expect("parses").remove(0);
    let event = invite::event_to_store(
        &inv,
        Some(&master),
        &["ann@example.com".to_owned()],
        Response::Accept,
    )
    .expect("event");
    let out = serialize_event_over_itip_instance(
        &event,
        stamp(),
        &stored,
        &inv.source,
        inv.recurrence_id.as_ref().expect("instance"),
    );
    assert!(!out.contains("X-OLD:1"), "{out}");
    assert_kept(
        OUTLOOK_INSTANCE,
        &out,
        &[
            "DTSTAMP",
            "ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
        ],
    );
    assert_kept(&outlook_series(), &out, &["DTSTAMP"]);
}

#[test]
fn a_message_time_zone_is_copied_when_the_stored_text_lacks_it() {
    let stored = "BEGIN:VCALENDAR\nVERSION:2.0\n\
        BEGIN:VTIMEZONE\nTZID:Europe/Berlin\nEND:VTIMEZONE\n\
        BEGIN:VEVENT\nUID:out@x\nDTSTAMP:20260101T000000Z\nSUMMARY:Planning\n\
        DTSTART;TZID=Europe/Berlin:20260112T090000\n\
        DTEND;TZID=Europe/Berlin:20260112T100000\n\
        RRULE:FREQ=WEEKLY;COUNT=4\n\
        ORGANIZER;CN=Bob Boss:MAILTO:bob@corp.example\n\
        SEQUENCE:0\nEND:VEVENT\nEND:VCALENDAR\n";
    let inv = itip(OUTLOOK_INSTANCE, "REQUEST");
    let master = parse_calendar(stored).expect("parses").remove(0);
    let event = invite::event_to_store(
        &inv,
        Some(&master),
        &["ann@example.com".to_owned()],
        Response::Accept,
    )
    .expect("event");
    let out = serialize_event_over_itip_instance(
        &event,
        stamp(),
        stored,
        &inv.source,
        inv.recurrence_id.as_ref().expect("instance"),
    );
    assert_eq!(
        out.matches("TZID:W. Europe Standard Time").count(),
        1,
        "{out}"
    );
}

#[test]
fn a_lone_instance_invitation_is_stored_with_every_line() {
    let inv = itip(OUTLOOK_INSTANCE, "REQUEST");
    let event = invite::event_to_store(
        &inv,
        None,
        &["ann@example.com".to_owned()],
        Response::Accept,
    )
    .expect("event");
    let out = serialize_event_from_itip(&event, stamp(), &inv.source);
    assert!(!out.contains("METHOD:"), "{out}");
    assert_kept(
        OUTLOOK_INSTANCE,
        &out,
        &[
            "DTSTAMP",
            "ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
        ],
    );
    assert!(out.contains("PARTSTAT=ACCEPTED"), "{out}");
}

#[tokio::test]
async fn answering_an_instance_only_update_keeps_the_organizers_override_lines() {
    let h = signed_in_on(harness(), report(&outlook_series())).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    let inv = itip(OUTLOOK_INSTANCE, "REQUEST");
    h.service
        .respond_invitation(
            &inv,
            &["ann@example.com".to_owned()],
            Response::Accept,
            Some(&work),
            DeclineMode::Remove,
        )
        .await
        .expect("responds");
    let body = last_put(&h);
    assert_kept(
        OUTLOOK_INSTANCE,
        &body,
        &[
            "DTSTAMP",
            "ATTENDEE;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION",
        ],
    );
    assert_kept(&outlook_series(), &body, &["DTSTAMP"]);
    assert!(body.contains("PARTSTAT=ACCEPTED"), "{body}");
    assert!(!body.contains("METHOD:"), "{body}");
}

#[tokio::test]
async fn occurrence_move_updates_times_and_keeps_override_lines() {
    let h = signed_in_on(harness(), report(THUNDERBIRD)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    let mut moved = draft("Standup (moved)");
    moved.location = String::new();
    moved.start = "2026-01-14T13:30:00".to_owned();
    moved.end = "2026-01-14T14:00:00".to_owned();
    moved.reminders = vec![5];
    h.service
        .update_occurrence(&work, "tb@x", "2026-01-14T09:00:00", &moved)
        .await
        .expect("moves occurrence");
    let body = last_put(&h);
    assert_kept(
        THUNDERBIRD,
        &body,
        &[
            "DTSTAMP",
            "SEQUENCE",
            "DTSTART;TZID=Europe/Berlin:20260114T100000",
            "DTEND;TZID=Europe/Berlin:20260114T101500",
        ],
    );
    let put_lines = lines(&body);
    assert!(put_lines.contains(&"DTSTART;TZID=Europe/Berlin:20260114T133000".to_owned()));
    assert!(put_lines.contains(&"DTEND;TZID=Europe/Berlin:20260114T140000".to_owned()));
    assert!(put_lines.contains(&"X-MOZ-OVERRIDE:keep-me".to_owned()));
    assert!(put_lines.contains(&"CLASS:CONFIDENTIAL".to_owned()));
}

#[tokio::test]
async fn master_edit_on_series_with_overrides_keeps_both() {
    let h = signed_in_on(harness(), report(THUNDERBIRD)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    let mut edit = restate(THUNDERBIRD, "Standup (series renamed)");
    edit.location = "Room 12".to_owned();
    h.service
        .update_event(&work, "tb@x", &edit)
        .await
        .expect("updates master");
    let body = last_put(&h);
    assert_kept(
        THUNDERBIRD,
        &body,
        &["DTSTAMP", "SEQUENCE", "SUMMARY:Standup"],
    );
    let put_lines = lines(&body);
    assert!(put_lines.contains(&"SUMMARY:Standup (series renamed)".to_owned()));
    assert!(put_lines.contains(&"LOCATION:Room 12".to_owned()));
    assert!(put_lines.contains(&"SUMMARY:Standup (moved)".to_owned()));
    assert!(put_lines.contains(&"X-MOZ-OVERRIDE:keep-me".to_owned()));
    assert!(put_lines.contains(&"X-MOZ-GENERATION:3".to_owned()));
}

#[test]
fn long_folded_lines_survive_and_refold_within_limit() {
    let long_x = "a".repeat(200);
    let folded_x = format!(
        "X-LONG:{}\r\n {}\r\n {}",
        &long_x[..68],
        &long_x[68..142],
        &long_x[142..]
    );
    let stored = GOOGLE
        .replace('\n', "\r\n")
        .replace("TRANSP:OPAQUE", &format!("TRANSP:OPAQUE\r\n{folded_x}"));
    let base = &parse_calendar(&stored).expect("parses")[0];
    let mut draft = restate(&stored, &"S".repeat(120));
    draft.location = "Berlin".to_owned();
    let updated = crate::api::apply_draft(&base.uid, &draft, Some(base)).expect("applies");
    let out = serialize_event_over(&updated, stamp(), Some(&stored));
    assert!(lines(&out).contains(&format!("X-LONG:{long_x}")), "{out}");
    assert!(
        lines(&out).contains(&format!("SUMMARY:{}", "S".repeat(120))),
        "{out}"
    );
    for physical in out.split("\r\n").filter(|line| !line.is_empty()) {
        assert!(
            physical.len() <= 75,
            "physical line exceeded 75 octets ({}): {physical}",
            physical.len()
        );
    }
}

#[tokio::test]
async fn deleting_an_override_removes_its_component_and_adds_exdate() {
    let h = signed_in_on(harness(), report(THUNDERBIRD)).await;
    h.service.sync_all().await;
    let work = h.service.calendars()[0].id.clone();
    h.fake.route(
        Method::Put,
        "*",
        "",
        response(204, &[("etag", "\"e2\"")], ""),
    );
    h.service
        .delete_occurrence(&work, "tb@x", "2026-01-14T09:00:00")
        .await
        .expect("deletes override");
    let body = last_put(&h);
    assert!(!body.contains("X-MOZ-OVERRIDE:keep-me"), "{body}");
    assert!(!body.contains("SUMMARY:Standup (moved)"), "{body}");
    let put_lines = lines(&body);
    assert!(put_lines.contains(&"EXDATE;TZID=Europe/Berlin:20260114T090000".to_owned()));
    assert!(put_lines.contains(&"X-MOZ-GENERATION:3".to_owned()));
    assert!(put_lines.contains(&"CATEGORIES:Work".to_owned()));
}

#[test]
fn an_away_or_focus_event_is_read_written_and_patched_with_its_marks() {
    use crate::model::EventKind;
    // Outlook marks an away event with its busy status alone.
    let away = OUTLOOK.replace(
        "X-MICROSOFT-CDO-BUSYSTATUS:FREE",
        "X-MICROSOFT-CDO-BUSYSTATUS:OOF",
    );
    assert_eq!(
        parse_calendar(&away).expect("parses")[0].kind,
        EventKind::OutOfOffice
    );
    assert_eq!(
        parse_calendar(OUTLOOK).expect("parses")[0].kind,
        EventKind::Default
    );

    // Making it focus time replaces only the two marks.
    let base = &parse_calendar(OUTLOOK).expect("parses")[0];
    let mut draft = restate(OUTLOOK, "Planning");
    draft.kind = Some("focus_time".to_owned());
    let focused = crate::api::apply_draft(&base.uid, &draft, Some(base)).expect("applies");
    let out = serialize_event_over(&focused, stamp(), Some(OUTLOOK));
    assert_kept(
        OUTLOOK,
        &out,
        &["DTSTAMP", "SEQUENCE", "X-MICROSOFT-CDO-BUSYSTATUS"],
    );
    let written = lines(&out);
    assert!(written.contains(&"X-ZEPHIUM-EVENT-TYPE:FOCUS-TIME".to_owned()));
    assert!(written.contains(&"X-MICROSOFT-CDO-BUSYSTATUS:BUSY".to_owned()));
    assert!(!written.contains(&"X-MICROSOFT-CDO-BUSYSTATUS:FREE".to_owned()));
    assert_eq!(
        parse_calendar(&out).expect("reads back")[0].kind,
        EventKind::FocusTime
    );

    // Back to an ordinary event drops both marks; leaving the kind out keeps it.
    draft.kind = Some("default".to_owned());
    let plain = crate::api::apply_draft(&base.uid, &draft, Some(&focused)).expect("applies");
    let back = serialize_event_over(&plain, stamp(), Some(&out));
    assert!(!back.contains("X-ZEPHIUM-EVENT-TYPE"), "{back}");
    assert!(!back.contains("X-MICROSOFT-CDO-BUSYSTATUS"), "{back}");
    draft.kind = None;
    let kept = crate::api::apply_draft(&base.uid, &draft, Some(&focused)).expect("applies");
    assert_eq!(kept.kind, EventKind::FocusTime);
    draft.kind = Some("vacation".to_owned());
    assert!(crate::api::apply_draft(&base.uid, &draft, Some(base)).is_err());

    // A new event writes them whole.
    let mut fresh = focused.clone();
    fresh.kind = EventKind::OutOfOffice;
    let text = crate::ical::serialize_event(&fresh, stamp());
    assert!(
        text.contains("X-ZEPHIUM-EVENT-TYPE:OUT-OF-OFFICE"),
        "{text}"
    );
    assert!(text.contains("X-MICROSOFT-CDO-BUSYSTATUS:OOF"), "{text}");
    assert_eq!(
        parse_calendar(&text).expect("reads back")[0].kind,
        EventKind::OutOfOffice
    );
}
