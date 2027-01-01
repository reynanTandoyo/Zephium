//! Google and Microsoft Graph accounts against scripted HTTP answers and a
//! fake token port: parsing, incremental sync, expired tokens, refresh and
//! error mapping. No test touches the network or a vault.

use super::{response, utc};
use crate::api::{CalendarAccountKindV1, CalendarAccountV1, CalendarEventDraftV1, CalendarOAuthV1};
use crate::error::{CalendarError, Result};
use crate::http::{HttpClient, HttpRequest, HttpResponse, Method};
use crate::model::TimeKind;
use crate::persist::StoreCalendar;
use crate::provider::{google, graph, Item};
use crate::service::CalendarService;
use crate::store::{CalendarStorage, MemoryEventCache, MemorySecrets, MemoryStorage, StoredState};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zephium_oauth::flow::Grant;
use zephium_oauth::manager::{AccessTokenSource, TokenSessions};
use zephium_oauth::provider::{ClientConfig, Provider, Purpose};
use zephium_oauth::{BoxFuture, OAuthError};
use zeroize::Zeroizing;

// -- fakes ---------------------------------------------------------------------

/// Answers requests from a queue, in order; an empty queue answers 404.
#[derive(Default)]
struct Script {
    queue: Mutex<VecDeque<HttpResponse>>,
    seen: Mutex<Vec<HttpRequest>>,
    /// What the plain Microsoft window lists: the events of the last full
    /// round of the delta, and the ones a test adds with `only_in_window`.
    window: Mutex<Vec<Value>>,
    only_in_window: Mutex<Vec<Value>>,
}

impl Script {
    fn push(&self, status: u16, body: &Value) {
        self.queue
            .lock()
            .unwrap()
            .push_back(response(status, &[], &body.to_string()));
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.seen.lock().unwrap().clone()
    }

    fn url(&self, index: usize) -> String {
        self.requests()[index].url.to_string()
    }

    fn bearer(&self, index: usize) -> String {
        self.requests()[index]
            .bearer
            .as_ref()
            .map(|token| token.expose().to_owned())
            .unwrap_or_default()
    }

    fn body(&self, index: usize) -> Value {
        serde_json::from_slice(&self.requests()[index].body).unwrap_or(Value::Null)
    }
}

#[async_trait]
impl HttpClient for Script {
    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse> {
        let url = request.url.clone();
        self.seen.lock().unwrap().push(request);
        let mut window = self.window.lock().unwrap();
        if url.path().ends_with("/calendarView") {
            window.extend(self.only_in_window.lock().unwrap().iter().cloned());
            return Ok(response(200, &[], &json!({"value": *window}).to_string()));
        }
        let answer = self
            .queue
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| response(404, &[], ""));
        if url.path().ends_with("/calendarView/delta") {
            if url.query_pairs().any(|(key, _)| key == "startDateTime") {
                window.clear();
            }
            let page: Value = serde_json::from_slice(&answer.body).unwrap_or_default();
            window.extend(page["value"].as_array().into_iter().flatten().cloned());
        }
        Ok(answer)
    }
}

/// Hands out `tok-<generation>`; `invalidate` starts a new generation, like a
/// refresh would.
#[derive(Default)]
struct FakeTokens {
    generation: AtomicUsize,
    adopted: Mutex<Vec<String>>,
    signed_out: Mutex<Vec<String>>,
    fail: Mutex<Option<OAuthError>>,
}

impl AccessTokenSource for FakeTokens {
    fn access_token<'a>(
        &'a self,
        _account_id: &'a str,
        _config: &'a ClientConfig,
        purpose: Purpose,
    ) -> BoxFuture<'a, zephium_oauth::Result<Zeroizing<String>>> {
        Box::pin(async move {
            assert_eq!(purpose, Purpose::Calendar);
            if let Some(error) = *self.fail.lock().unwrap() {
                return Err(error);
            }
            Ok(Zeroizing::new(format!(
                "tok-{}",
                self.generation.load(Ordering::SeqCst)
            )))
        })
    }
}

impl TokenSessions for FakeTokens {
    fn adopt<'a>(
        &'a self,
        account_id: &'a str,
        _grant: &'a Grant,
    ) -> BoxFuture<'a, zephium_oauth::Result<()>> {
        Box::pin(async move {
            self.adopted.lock().unwrap().push(account_id.to_owned());
            Ok(())
        })
    }

    fn invalidate<'a>(&'a self, _account_id: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.generation.fetch_add(1, Ordering::SeqCst);
        })
    }

    fn sign_out<'a>(&'a self, account_id: &'a str) -> BoxFuture<'a, zephium_oauth::Result<()>> {
        Box::pin(async move {
            self.signed_out.lock().unwrap().push(account_id.to_owned());
            Ok(())
        })
    }
}

struct Rig {
    http: Arc<Script>,
    tokens: Arc<FakeTokens>,
    service: CalendarService,
}

fn rig() -> Rig {
    let http = Arc::new(Script::default());
    let tokens = Arc::new(FakeTokens::default());
    let service = CalendarService::with_cache(
        http.clone(),
        Arc::new(MemoryStorage::default()),
        Arc::new(MemorySecrets::default()),
        Arc::new(MemoryEventCache::default()),
        Arc::new(|| utc("2026-01-10T12:00:00Z")),
    )
    .expect("service")
    .with_oauth(tokens.clone());
    Rig {
        http,
        tokens,
        service,
    }
}

fn grant(provider: Provider, purposes: Vec<Purpose>) -> Grant {
    Grant {
        config: ClientConfig {
            provider,
            client_id: "client-1".to_owned(),
            tenant: None,
        },
        client_secret: None,
        access_token: Zeroizing::new("first".to_owned()),
        refresh_token: Zeroizing::new("refresh".to_owned()),
        lifetime: Duration::from_secs(3600),
        purposes,
        account_email: None,
    }
}

fn google_calendars() -> Value {
    json!({"items": [
        {"id": "ann@example.com", "summary": "Ann", "accessRole": "owner",
         "primary": true, "backgroundColor": "#9fe1e7"},
        {"id": "en.german#holiday@group.v.calendar.google.com", "summary": "Holidays",
         "accessRole": "reader"},
        {"id": "busy@example.com", "summary": "Busy", "accessRole": "freeBusyReader"}
    ]})
}

async fn google_rig() -> Rig {
    let rig = rig();
    rig.http.push(200, &google_calendars());
    rig.service
        .add_oauth_account(&grant(Provider::Google, vec![Purpose::Calendar]), None)
        .await
        .expect("account");
    rig
}

fn berlin(date_time: &str) -> Value {
    json!({"dateTime": date_time, "timeZone": "Europe/Berlin"})
}

fn google_first_sync() -> (Value, Value) {
    (
        json!({"items": [
            {"id": "hol1", "status": "confirmed", "summary": "Holiday", "etag": "\"e1\"",
             "start": {"date": "2026-01-12"}, "end": {"date": "2026-01-13"}}
        ], "nextPageToken": "P2"}),
        json!({"items": [
            {"id": "wk", "summary": "Standup", "etag": "\"w1\"",
             "start": berlin("2026-01-12T09:00:00+01:00"),
             "end": berlin("2026-01-12T09:30:00+01:00"),
             "recurrence": ["RRULE:FREQ=WEEKLY;BYDAY=MO",
                            "EXDATE;TZID=Europe/Berlin:20260126T090000"]},
            {"id": "wk_20260119T080000Z", "summary": "Standup (moved)",
             "recurringEventId": "wk",
             "originalStartTime": berlin("2026-01-19T09:00:00+01:00"),
             "start": berlin("2026-01-19T10:00:00+01:00"),
             "end": berlin("2026-01-19T10:30:00+01:00")}
        ], "nextSyncToken": "S1"}),
    )
}

fn summaries(rig: &Rig, from: &str, to: &str) -> Vec<String> {
    rig.service
        .events(utc(from), utc(to))
        .expect("events")
        .occurrences
        .into_iter()
        .map(|o| format!("{} {}", o.summary, o.start))
        .collect()
}

fn draft(summary: &str, rrule: Option<&str>) -> CalendarEventDraftV1 {
    CalendarEventDraftV1 {
        summary: summary.to_owned(),
        description: "Notes".to_owned(),
        location: "Room 1".to_owned(),
        start: "2026-01-13T10:00:00".to_owned(),
        end: "2026-01-13T11:00:00".to_owned(),
        all_day: false,
        tzid: Some("Europe/Berlin".to_owned()),
        rrule: rrule.map(str::to_owned),
        reminders: vec![10],
        recurrence: None,
        url: None,
        online_meeting: None,
        kind: None,
        attendees: None,
    }
}

// -- pure parsing -----------------------------------------------------------------

#[test]
fn google_events_map_all_day_zoned_recurring_and_exceptions() {
    let all_day = json!({"id": "a", "summary": "Day", "start": {"date": "2026-03-01"},
                         "end": {"date": "2026-03-02"}});
    let Some(Item::Event { event, .. }) = google::parse_event(&all_day) else {
        panic!("event");
    };
    assert!(event.start.is_date() && event.end.local.to_string().starts_with("2026-03-02"));

    let timed = json!({"id": "t", "summary": "Call", "status": "tentative",
        "start": berlin("2026-03-10T09:00:00+01:00"), "end": berlin("2026-03-10T10:00:00+01:00"),
        "attendees": [{"email": "bo@example.com", "responseStatus": "accepted"}, {"displayName": "x"}],
        "reminders": {"useDefault": false, "overrides": [{"method": "popup", "minutes": 15}]},
        "hangoutLink": "https://meet.google.com/abc"});
    let Some(Item::Event { event, .. }) = google::parse_event(&timed) else {
        panic!("event");
    };
    assert!(matches!(event.start.kind, TimeKind::Zoned(_)));
    assert_eq!(event.start.local.to_string(), "2026-03-10T09:00:00");
    assert_eq!(event.attendees.len(), 1);
    assert_eq!(event.alarms[0].minutes_before, 15);
    assert_eq!(event.url.as_deref(), Some("https://meet.google.com/abc"));

    // No zone name: the offset decides, the instant is kept as UTC.
    let offset = json!({"id": "o", "start": {"dateTime": "2026-03-10T09:00:00+02:00"},
                        "end": {"dateTime": "2026-03-10T10:00:00+02:00"}});
    let Some(Item::Event { event, .. }) = google::parse_event(&offset) else {
        panic!("event");
    };
    assert_eq!(event.start.kind, TimeKind::Utc);
    assert_eq!(event.start.local.to_string(), "2026-03-10T07:00:00");

    let (_, second) = google_first_sync();
    let items = second["items"].as_array().unwrap();
    let Some(Item::Event { event, .. }) = google::parse_event(&items[0]) else {
        panic!("master");
    };
    assert_eq!(event.rrule.as_deref(), Some("FREQ=WEEKLY;BYDAY=MO"));
    assert_eq!(event.exdates.len(), 1);
    let Some(Item::Occurrence {
        series,
        event: Some(moved),
        ..
    }) = google::parse_event(&items[1])
    else {
        panic!("exception");
    };
    assert_eq!(series, "wk");
    assert_eq!(moved.uid, "wk");
    assert!(moved.recurrence_id.is_some());

    let cancelled = json!({"id": "wk_x", "status": "cancelled", "recurringEventId": "wk",
        "originalStartTime": berlin("2026-02-02T09:00:00+01:00")});
    assert!(matches!(
        google::parse_event(&cancelled),
        Some(Item::Occurrence { event: None, .. })
    ));
    assert!(matches!(
        google::parse_event(&json!({"id": "hol1", "status": "cancelled"})),
        Some(Item::Gone { .. })
    ));
    // Malformed items are skipped, not fatal.
    assert!(google::parse_event(&json!({"id": "bad", "start": {"date": "nope"}})).is_none());
    assert!(google::parse_event(&json!({"summary": "no id"})).is_none());
}

#[test]
fn google_write_bodies_carry_times_recurrence_and_reminders() {
    let (_, second) = google_first_sync();
    let Some(Item::Event { event, .. }) = google::parse_event(&second["items"][0]) else {
        panic!("master");
    };
    let body = google::event_body(&event, true);
    assert_eq!(
        body["recurrence"],
        json!([
            "RRULE:FREQ=WEEKLY;BYDAY=MO",
            "EXDATE;TZID=Europe/Berlin:20260126T090000"
        ])
    );
    assert_eq!(body["start"]["timeZone"], "Europe/Berlin");
    assert_eq!(body["start"]["dateTime"], "2026-01-12T09:00:00");
    assert_eq!(body["start"]["date"], Value::Null);
    let occurrence = google::event_body(&event, false);
    assert!(occurrence.get("recurrence").is_none());
    let all_day = google::parse_event(
        &json!({"id": "a", "start": {"date": "2026-03-01"}, "end": {"date": "2026-03-02"}}),
    );
    let Some(Item::Event { event, .. }) = all_day else {
        panic!("event");
    };
    assert_eq!(
        google::event_body(&event, true)["start"]["date"],
        "2026-03-01"
    );
    assert_eq!(google::event_body(&event, true)["recurrence"], Value::Null);
    assert_eq!(
        google::instance_id(
            "wk",
            false,
            &crate::model::EventTime::utc(utc("2026-01-19T08:00:00Z"))
        ),
        "wk_20260119T080000Z"
    );
}

fn graph_event(id: &str, subject: &str, start: &str, end: &str) -> Value {
    json!({"id": id, "subject": subject, "type": "singleInstance", "isAllDay": false,
           "start": {"dateTime": format!("{start}.0000000"), "timeZone": "UTC"},
           "end": {"dateTime": format!("{end}.0000000"), "timeZone": "UTC"}})
}

#[test]
fn graph_events_map_all_day_removed_and_series_masters() {
    let Some(Item::Event { event, .. }) = graph::parse_event(&graph_event(
        "e1",
        "Review",
        "2026-01-13T09:00:00",
        "2026-01-13T10:00:00",
    )) else {
        panic!("event");
    };
    assert_eq!(event.start.kind, TimeKind::Utc);

    let all_day = json!({"id": "d", "subject": "Offsite", "isAllDay": true,
        "start": {"dateTime": "2026-01-14T00:00:00.0000000", "timeZone": "UTC"},
        "end": {"dateTime": "2026-01-15T00:00:00.0000000", "timeZone": "UTC"}});
    let Some(Item::Event { event, .. }) = graph::parse_event(&all_day) else {
        panic!("event");
    };
    assert!(event.start.is_date());
    assert_eq!(event.end.local.to_string(), "2026-01-15T00:00:00");

    let zoned = json!({"id": "z", "subject": "Berlin", "isAllDay": false,
        "start": {"dateTime": "2026-01-14T09:00:00.0000000", "timeZone": "W. Europe Standard Time"},
        "end": {"dateTime": "2026-01-14T10:00:00.0000000", "timeZone": "W. Europe Standard Time"}});
    let Some(Item::Event { event, .. }) = graph::parse_event(&zoned) else {
        panic!("event");
    };
    assert!(matches!(event.start.kind, TimeKind::Zoned(_)));
    let unknown = json!({"id": "u", "isAllDay": false,
        "start": {"dateTime": "2026-01-14T09:00:00.0000000", "timeZone": "Nowhere Standard Time"},
        "end": {"dateTime": "2026-01-14T10:00:00.0000000", "timeZone": "Nowhere Standard Time"}});
    assert!(graph::parse_event(&unknown).is_none());

    assert!(matches!(
        graph::parse_event(&json!({"id": "r", "@removed": {"reason": "deleted"}})),
        Some(Item::Gone { .. })
    ));
    let mut cancelled = graph_event("c", "x", "2026-01-13T09:00:00", "2026-01-13T10:00:00");
    cancelled["isCancelled"] = json!(true);
    assert!(matches!(
        graph::parse_event(&cancelled),
        Some(Item::Gone { .. })
    ));

    let mut master = graph_event("m", "Weekly", "2026-01-13T09:00:00", "2026-01-13T10:00:00");
    master["type"] = json!("seriesMaster");
    master["recurrence"] = json!({
        "pattern": {"type": "relativeMonthly", "interval": 1,
                    "daysOfWeek": ["tuesday"], "index": "second"},
        "range": {"type": "numbered", "startDate": "2026-01-13", "numberOfOccurrences": 6}});
    master["cancelledOccurrences"] = json!(["OID.AAA=.2026-02-10"]);
    let Some(Item::Event { event, .. }) = graph::parse_event(&master) else {
        panic!("master");
    };
    assert_eq!(
        event.rrule.as_deref(),
        Some("FREQ=MONTHLY;BYDAY=2TU;COUNT=6")
    );
    assert_eq!(event.exdates.len(), 1);
    assert_eq!(event.exdates[0].local.to_string(), "2026-02-10T09:00:00");

    master["recurrence"]["pattern"] = json!({"type": "weekly", "interval": 2,
        "daysOfWeek": ["monday", "friday"], "firstDayOfWeek": "sunday"});
    master["recurrence"]["range"] = json!({"type": "endDate", "startDate": "2026-01-13",
                                           "endDate": "2026-06-30"});
    let Some(Item::Event { event, .. }) = graph::parse_event(&master) else {
        panic!("master");
    };
    assert_eq!(
        event.rrule.as_deref(),
        Some("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;UNTIL=20260630T235959Z")
    );
}

#[test]
fn rrules_map_to_graph_patterns_and_unsupported_ones_are_refused() {
    let start = crate::model::EventTime::utc(utc("2026-01-13T09:00:00Z"));
    let weekly = graph::recurrence_json("FREQ=WEEKLY;BYDAY=MO,WE;COUNT=5", &start).unwrap();
    assert_eq!(weekly["pattern"]["type"], "weekly");
    assert_eq!(
        weekly["pattern"]["daysOfWeek"],
        json!(["monday", "wednesday"])
    );
    assert_eq!(weekly["range"]["type"], "numbered");
    assert_eq!(weekly["range"]["numberOfOccurrences"], 5);
    // A weekly rule without BYDAY repeats on the start's weekday (a Tuesday).
    let plain = graph::recurrence_json("FREQ=WEEKLY", &start).unwrap();
    assert_eq!(plain["pattern"]["daysOfWeek"], json!(["tuesday"]));
    assert_eq!(plain["range"]["type"], "noEnd");
    let last_friday = graph::recurrence_json("FREQ=MONTHLY;BYDAY=-1FR", &start).unwrap();
    assert_eq!(last_friday["pattern"]["type"], "relativeMonthly");
    assert_eq!(last_friday["pattern"]["index"], "last");
    let monthly = graph::recurrence_json("FREQ=MONTHLY;INTERVAL=2", &start).unwrap();
    assert_eq!(monthly["pattern"]["type"], "absoluteMonthly");
    assert_eq!(monthly["pattern"]["dayOfMonth"], 13);
    let yearly = graph::recurrence_json("FREQ=YEARLY;UNTIL=20300101", &start).unwrap();
    assert_eq!(yearly["pattern"]["type"], "absoluteYearly");
    assert_eq!(yearly["pattern"]["month"], 1);
    assert_eq!(yearly["range"]["endDate"], "2030-01-01");
    for rule in [
        "FREQ=MONTHLY;BYMONTHDAY=1,15",
        "FREQ=MONTHLY;BYDAY=MO,TU;BYSETPOS=1",
        "FREQ=HOURLY",
        "FREQ=MONTHLY;BYMONTHDAY=-1",
    ] {
        assert_eq!(
            graph::recurrence_json(rule, &start).unwrap_err(),
            CalendarError::Unsupported,
            "{rule}"
        );
    }
}

// -- Google service ---------------------------------------------------------------

#[tokio::test]
async fn a_google_account_lists_calendars_and_keeps_the_oauth_client() {
    let rig = google_rig().await;
    let accounts = rig.service.accounts();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].kind, CalendarAccountKindV1::Google);
    assert_eq!(accounts[0].username.as_deref(), Some("ann@example.com"));
    assert_eq!(
        accounts[0].oauth,
        Some(CalendarOAuthV1 {
            client_id: "client-1".to_owned(),
            tenant: None
        })
    );
    // The free/busy-only calendar is skipped; the reader calendar is read-only.
    let calendars = rig.service.calendars();
    assert_eq!(calendars.len(), 2);
    assert!(!calendars[0].read_only && calendars[1].read_only);
    assert_eq!(calendars[0].color.as_deref(), Some("#9FE1E7"));
    assert!(calendars[1].url.contains("en.german%23holiday%40group"));
    assert_eq!(rig.tokens.adopted.lock().unwrap().len(), 1);
    assert_eq!(rig.http.bearer(0), "tok-0");

    // A second sign-in of the same address is refused and signs itself out.
    rig.http.push(200, &google_calendars());
    let again = rig
        .service
        .add_oauth_account(&grant(Provider::Google, vec![Purpose::Calendar]), None)
        .await;
    assert_eq!(again.unwrap_err(), CalendarError::InvalidInput);
    assert_eq!(rig.tokens.signed_out.lock().unwrap().len(), 1);
    assert_eq!(rig.service.accounts().len(), 1);
}

#[tokio::test]
async fn a_grant_without_the_calendar_purpose_is_refused() {
    let rig = rig();
    let result = rig
        .service
        .add_oauth_account(&grant(Provider::Google, vec![Purpose::Mail]), None)
        .await;
    assert_eq!(result.unwrap_err(), CalendarError::InvalidInput);
    assert!(rig.tokens.adopted.lock().unwrap().is_empty());
    assert!(rig.http.requests().is_empty());
}

#[tokio::test]
async fn a_failed_listing_leaves_no_account_and_no_tokens() {
    let rig = rig();
    rig.http.push(403, &json!({}));
    let result = rig
        .service
        .add_oauth_account(&grant(Provider::Google, vec![Purpose::Calendar]), None)
        .await;
    assert_eq!(result.unwrap_err(), CalendarError::Forbidden);
    assert!(rig.service.accounts().is_empty());
    assert_eq!(rig.tokens.signed_out.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn google_full_then_incremental_sync_folds_exceptions_and_deletions() {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http
        .push(200, &json!({"items": [], "nextSyncToken": "H1"}));
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    let first_events = rig.http.url(1);
    assert!(first_events.contains("singleEvents=false") && !first_events.contains("syncToken"));
    assert!(rig.http.url(2).contains("pageToken=P2"));
    assert_eq!(
        summaries(&rig, "2026-01-12T00:00:00Z", "2026-02-02T00:00:00Z"),
        [
            "Holiday 2026-01-12",
            "Standup 2026-01-12T08:00:00Z",
            "Standup (moved) 2026-01-19T09:00:00Z",
        ]
    );

    // Incremental: the 12 January standup is cancelled, the holiday deleted,
    // the moved one renamed.
    rig.http.push(
        200,
        &json!({"items": [
            {"id": "wk_20260112T080000Z", "status": "cancelled", "recurringEventId": "wk",
             "originalStartTime": berlin("2026-01-12T09:00:00+01:00")},
            {"id": "hol1", "status": "cancelled"},
            {"id": "wk_20260119T080000Z", "summary": "Standup (renamed)",
             "recurringEventId": "wk",
             "originalStartTime": berlin("2026-01-19T09:00:00+01:00"),
             "start": berlin("2026-01-19T10:00:00+01:00"),
             "end": berlin("2026-01-19T10:30:00+01:00")}
        ], "nextSyncToken": "S2"}),
    );
    rig.service.sync_all().await;
    let url = rig.http.url(rig.http.requests().len() - 2);
    assert!(url.contains("syncToken=S1"), "{url}");
    assert_eq!(
        summaries(&rig, "2026-01-12T00:00:00Z", "2026-02-02T00:00:00Z"),
        ["Standup (renamed) 2026-01-19T09:00:00Z"]
    );
}

#[tokio::test]
async fn an_expired_sync_token_falls_back_to_a_full_sync() {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http.push(200, &json!({"items": []}));
    rig.service.sync_all().await;
    let before = rig.http.requests().len();

    // Token S1 is stale: 410 fullSyncRequired, then the whole calendar again
    // (the holiday of the first sync is no longer there).
    rig.http.push(
        410,
        &json!({"error": {"code": 410, "errors": [{"reason": "fullSyncRequired"}]}}),
    );
    rig.http.push(
        200,
        &json!({"items": [{"id": "new", "summary": "Fresh",
            "start": {"date": "2026-01-20"}, "end": {"date": "2026-01-21"}}],
            "nextSyncToken": "S9"}),
    );
    rig.http.push(200, &json!({"items": []}));
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    assert!(rig.http.url(before).contains("syncToken=S1"));
    assert!(!rig.http.url(before + 1).contains("syncToken"));
    assert_eq!(
        summaries(&rig, "2026-01-01T00:00:00Z", "2026-02-02T00:00:00Z"),
        ["Fresh 2026-01-20"]
    );
}

#[tokio::test]
async fn a_401_refreshes_the_token_once_and_retries() {
    let rig = google_rig().await;
    rig.http.push(401, &json!({}));
    rig.http
        .push(200, &json!({"items": [], "nextSyncToken": "S1"}));
    rig.http.push(200, &json!({"items": []}));
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    // Requests 1 and 2 are the same call: first with the old token, then with
    // the refreshed one.
    assert_eq!(rig.http.bearer(1), "tok-0");
    assert_eq!(rig.http.bearer(2), "tok-1");
    assert_eq!(rig.http.url(1), rig.http.url(2));

    // A second 401 is the answer.
    rig.http.push(401, &json!({}));
    rig.http.push(401, &json!({}));
    rig.http.push(200, &json!({"items": []}));
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Unauthorized));
}

#[tokio::test]
async fn failures_map_to_the_closed_error_set() {
    let rig = google_rig().await;
    for (status, expected) in [
        (403, CalendarError::Forbidden),
        (404, CalendarError::NotFound),
        (429, CalendarError::Limit),
        (500, CalendarError::Server),
    ] {
        rig.http.push(status, &json!({"error": "secret text"}));
        let report = rig.service.sync_all().await;
        assert_eq!(report.outcomes[0].error, Some(expected), "{status}");
    }
    rig.http.push(200, &json!("not an object"));
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Parse));

    *rig.tokens.fail.lock().unwrap() = Some(OAuthError::SignInRequired);
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Unauthorized));
    *rig.tokens.fail.lock().unwrap() = Some(OAuthError::Offline);
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Network));
}

#[tokio::test]
async fn google_writes_use_the_api_and_update_the_cache() {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http.push(200, &json!({"items": []}));
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();

    // Create.
    rig.http.push(
        200,
        &json!({"id": "created1", "etag": "\"c1\"", "summary": "Planning",
                "start": berlin("2026-01-13T10:00:00+01:00"),
                "end": berlin("2026-01-13T11:00:00+01:00")}),
    );
    let created = rig
        .service
        .create_event(&calendar, &draft("Planning", None))
        .await
        .expect("create");
    assert_eq!(created.uid, "created1");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Post);
    assert!(rig.http.url(at).ends_with("/ann%40example.com/events"));
    assert_eq!(rig.http.body(at)["summary"], "Planning");
    assert_eq!(
        rig.http.body(at)["reminders"]["overrides"][0]["minutes"],
        10
    );
    assert!(
        summaries(&rig, "2026-01-13T00:00:00Z", "2026-01-14T00:00:00Z")
            .contains(&"Planning 2026-01-13T09:00:00Z".to_owned())
    );

    // Update: guarded by the ETag the cache holds.
    rig.http.push(
        200,
        &json!({"id": "created1", "etag": "\"c2\"", "summary": "Planning 2",
                "start": berlin("2026-01-13T10:00:00+01:00"),
                "end": berlin("2026-01-13T11:00:00+01:00")}),
    );
    rig.service
        .update_event(&calendar, "created1", &draft("Planning 2", None))
        .await
        .expect("update");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Patch);
    assert!(rig.http.requests()[at]
        .headers
        .contains(&("if-match", "\"c1\"".to_owned())));

    // A concurrent change is a conflict.
    rig.http.push(412, &json!({}));
    let conflict = rig
        .service
        .update_event(&calendar, "created1", &draft("Planning 3", None))
        .await;
    assert_eq!(conflict.unwrap_err(), CalendarError::Conflict);

    // One occurrence of the series: the instance id is built from its start.
    rig.http.push(
        200,
        &json!({"id": "wk_20260112T080000Z", "summary": "Standup (short)",
                "recurringEventId": "wk",
                "originalStartTime": berlin("2026-01-12T09:00:00+01:00"),
                "start": berlin("2026-01-12T09:00:00+01:00"),
                "end": berlin("2026-01-12T09:15:00+01:00")}),
    );
    let mut occurrence = draft("Standup (short)", None);
    occurrence.start = "2026-01-12T09:00:00".to_owned();
    occurrence.end = "2026-01-12T09:15:00".to_owned();
    rig.service
        .update_occurrence(&calendar, "wk", "2026-01-12T08:00:00Z", &occurrence)
        .await
        .expect("occurrence");
    let at = rig.http.requests().len() - 1;
    assert!(rig.http.url(at).ends_with("/events/wk_20260112T080000Z"));
    assert!(
        summaries(&rig, "2026-01-12T00:00:00Z", "2026-01-13T00:00:00Z")
            .contains(&"Standup (short) 2026-01-12T08:00:00Z".to_owned())
    );

    // Delete one occurrence, then a whole event.
    rig.http.push(204, &Value::Null);
    rig.service
        .delete_occurrence(&calendar, "wk", "2026-01-19T08:00:00Z")
        .await
        .expect("delete occurrence");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Delete);
    assert!(rig.http.url(at).ends_with("/events/wk_20260119T080000Z"));
    let on_19 = || summaries(&rig, "2026-01-19T00:00:00Z", "2026-01-20T00:00:00Z");
    let back = "Standup again 2026-01-19T08:00:00Z".to_owned();
    assert!(!on_19().iter().any(|line| line.starts_with("Standup")));

    // Writing the deleted occurrence brings it back: Google needs its status.
    rig.http.push(
        200,
        &json!({"id": "wk_20260119T080000Z", "summary": "Standup again",
                "recurringEventId": "wk", "status": "confirmed",
                "originalStartTime": berlin("2026-01-19T09:00:00+01:00"),
                "start": berlin("2026-01-19T09:00:00+01:00"),
                "end": berlin("2026-01-19T09:15:00+01:00")}),
    );
    let mut again = draft("Standup again", None);
    again.start = "2026-01-19T09:00:00".to_owned();
    again.end = "2026-01-19T09:15:00".to_owned();
    rig.service
        .update_occurrence(&calendar, "wk", "2026-01-19T08:00:00Z", &again)
        .await
        .expect("occurrence back");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.body(at)["status"], "confirmed");
    assert!(on_19().contains(&back));
    rig.http.push(204, &Value::Null);
    rig.service
        .delete_event(&calendar, "created1")
        .await
        .expect("delete");
    assert!(
        !summaries(&rig, "2026-01-13T00:00:00Z", "2026-01-14T00:00:00Z")
            .iter()
            .any(|line| line.starts_with("Planning"))
    );

    // Read-only calendars refuse writes without any request.
    let holidays = rig.service.calendars()[1].id.clone();
    let before = rig.http.requests().len();
    let refused = rig
        .service
        .create_event(&holidays, &draft("No", None))
        .await;
    assert_eq!(refused.unwrap_err(), CalendarError::ReadOnly);
    assert_eq!(rig.http.requests().len(), before);
}

/// A synced Google rig with one event "created1" created through the service
/// (cached ETag `"c1"`), as a person's own new event.
async fn google_rig_with_created_event() -> (Rig, String) {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http.push(200, &json!({"items": []}));
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();
    rig.http.push(200, &created_event_json("c1", "Planning"));
    rig.service
        .create_event(&calendar, &draft("Planning", None))
        .await
        .expect("create");
    (rig, calendar)
}

fn created_event_json(etag: &str, summary: &str) -> Value {
    json!({"id": "created1", "etag": format!("\"{etag}\""), "summary": summary,
           "start": berlin("2026-01-13T10:00:00+01:00"),
           "end": berlin("2026-01-13T11:00:00+01:00")})
}

fn planning_is_cached(rig: &Rig, summary: &str) -> bool {
    summaries(rig, "2026-01-13T00:00:00Z", "2026-01-14T00:00:00Z")
        .contains(&format!("{summary} 2026-01-13T09:00:00Z"))
}

#[tokio::test]
async fn a_google_delete_conflict_with_an_unchanged_event_retries_with_the_fresh_etag() {
    let (rig, calendar) = google_rig_with_created_event().await;
    let before = rig.http.requests().len();
    rig.http.push(412, &json!({}));
    rig.http.push(200, &created_event_json("c9", "Planning"));
    rig.http.push(204, &Value::Null);
    rig.service
        .delete_event(&calendar, "created1")
        .await
        .expect("delete after an ETag-only change");
    let requests = rig.http.requests();
    assert_eq!(requests.len(), before + 3);
    assert_eq!(requests[before].method, Method::Delete);
    assert!(requests[before]
        .headers
        .contains(&("if-match", "\"c1\"".to_owned())));
    assert_eq!(requests[before + 1].method, Method::Get);
    assert_eq!(requests[before + 2].method, Method::Delete);
    assert!(requests[before + 2]
        .headers
        .contains(&("if-match", "\"c9\"".to_owned())));
    assert!(!planning_is_cached(&rig, "Planning"));
}

#[tokio::test]
async fn a_google_delete_conflict_with_a_changed_event_stays_a_conflict() {
    let (rig, calendar) = google_rig_with_created_event().await;
    let before = rig.http.requests().len();
    rig.http.push(412, &json!({}));
    rig.http
        .push(200, &created_event_json("c9", "Planning moved by Bo"));
    let result = rig.service.delete_event(&calendar, "created1").await;
    assert_eq!(result.unwrap_err(), CalendarError::Conflict);
    let requests = rig.http.requests();
    // One DELETE and one GET: nothing was deleted a second time.
    assert_eq!(requests.len(), before + 2);
    assert_eq!(requests[before + 1].method, Method::Get);
    assert!(planning_is_cached(&rig, "Planning moved by Bo"));
    assert!(!planning_is_cached(&rig, "Planning"));
}

#[tokio::test]
async fn a_google_delete_conflict_for_a_gone_event_succeeds() {
    let (rig, calendar) = google_rig_with_created_event().await;
    rig.http.push(412, &json!({}));
    rig.http.push(404, &json!({}));
    rig.service
        .delete_event(&calendar, "created1")
        .await
        .expect("already gone");
    assert!(!planning_is_cached(&rig, "Planning"));
}

#[tokio::test]
async fn a_google_delete_conflict_stays_a_conflict_when_the_re_read_fails() {
    let (rig, calendar) = google_rig_with_created_event().await;
    let before = rig.http.requests().len();
    rig.http.push(412, &json!({}));
    rig.http.push(500, &json!({}));
    let result = rig.service.delete_event(&calendar, "created1").await;
    assert_eq!(result.unwrap_err(), CalendarError::Conflict);
    assert_eq!(rig.http.requests().len(), before + 2);
    assert!(planning_is_cached(&rig, "Planning"));
}

#[tokio::test]
async fn a_google_series_update_conflict_over_a_locally_deleted_date_is_sent_again() {
    let (rig, calendar) = google_rig_with_created_event().await;
    rig.http.push(204, &Value::Null);
    rig.service
        .delete_occurrence(&calendar, "wk", "2026-02-02T08:00:00Z")
        .await
        .expect("delete occurrence");
    // The server's series does not name the date Zephium deleted.
    let series = |etag: &str, summary: &str| {
        json!({"id": "wk", "summary": summary, "etag": format!("\"{etag}\""),
               "start": berlin("2026-01-12T09:00:00+01:00"),
               "end": berlin("2026-01-12T09:30:00+01:00"),
               "recurrence": ["RRULE:FREQ=WEEKLY;BYDAY=MO",
                              "EXDATE;TZID=Europe/Berlin:20260126T090000"]})
    };
    let before = rig.http.requests().len();
    rig.http.push(412, &json!({}));
    rig.http.push(200, &series("w9", "Standup"));
    rig.http.push(200, &series("w10", "Daily"));
    let mut renamed = draft("Daily", Some("FREQ=WEEKLY;BYDAY=MO"));
    renamed.start = "2026-01-12T09:00:00".to_owned();
    renamed.end = "2026-01-12T09:30:00".to_owned();
    rig.service
        .update_event(&calendar, "wk", &renamed)
        .await
        .expect("update after an ETag-only change");
    let requests = rig.http.requests();
    assert_eq!(requests.len(), before + 3);
    assert_eq!(requests[before + 1].method, Method::Get);
    assert_eq!(requests[before + 2].method, Method::Patch);
    assert!(requests[before + 2]
        .headers
        .contains(&("if-match", "\"w9\"".to_owned())));
}

#[tokio::test]
async fn a_google_update_conflict_with_a_new_title_stays_a_conflict() {
    let (rig, calendar) = google_rig_with_created_event().await;
    let before = rig.http.requests().len();
    rig.http.push(412, &json!({}));
    rig.http
        .push(200, &created_event_json("c9", "Planning renamed by Bo"));
    let result = rig
        .service
        .update_event(&calendar, "created1", &draft("Mine", None))
        .await;
    assert_eq!(result.unwrap_err(), CalendarError::Conflict);
    assert_eq!(rig.http.requests().len(), before + 2);
    assert!(planning_is_cached(&rig, "Planning renamed by Bo"));
}

// -- Microsoft Graph service ------------------------------------------------------

const GRAPH_CAL: &str = "https://graph.microsoft.com/v1.0/me/calendars/AAA%3D";

async fn graph_rig() -> Rig {
    let rig = rig();
    rig.http.push(
        200,
        &json!({"value": [{"id": "AAA=", "name": "Calendar", "hexColor": "#0078D4",
                           "canEdit": true,
                           "owner": {"name": "Ann", "address": "ann@contoso.com"}}]}),
    );
    let mut g = grant(Provider::Microsoft, vec![Purpose::Calendar]);
    g.config.tenant = Some("contoso.onmicrosoft.com".to_owned());
    rig.service
        .add_oauth_account(&g, Some("Work"))
        .await
        .expect("account");
    rig
}

fn delta_link(token: &str) -> String {
    format!("{GRAPH_CAL}/calendarView/delta?$deltatoken={token}")
}

#[tokio::test]
async fn graph_delta_sync_applies_changes_and_removals() {
    let rig = graph_rig().await;
    let accounts = rig.service.accounts();
    assert_eq!(accounts[0].kind, CalendarAccountKindV1::Microsoft);
    assert_eq!(accounts[0].name, "Work");
    assert_eq!(
        accounts[0].oauth.as_ref().and_then(|o| o.tenant.as_deref()),
        Some("contoso.onmicrosoft.com")
    );
    rig.http.push(
        200,
        &json!({"value": [graph_event("e1", "Review", "2026-01-13T09:00:00", "2026-01-13T10:00:00")],
                "@odata.nextLink": format!("{GRAPH_CAL}/calendarView/delta?$skiptoken=x")}),
    );
    rig.http.push(
        200,
        &json!({"value": [
            json!({"id": "d", "subject": "Offsite", "isAllDay": true,
                   "start": {"dateTime": "2026-01-14T00:00:00.0000000", "timeZone": "UTC"},
                   "end": {"dateTime": "2026-01-15T00:00:00.0000000", "timeZone": "UTC"}}),
            graph_event("oc1", "Weekly", "2026-01-15T09:00:00", "2026-01-15T09:30:00"),
        ], "@odata.deltaLink": delta_link("d1")}),
    );
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    let first = rig.http.url(1);
    assert!(
        first.contains("/calendarView/delta?startDateTime=2025-07-14"),
        "{first}"
    );
    assert!(first.contains("endDateTime=2027-01-10"), "{first}");
    assert!(rig.http.requests()[1]
        .headers
        .iter()
        .any(|(name, value)| *name == "prefer" && value.contains("outlook.timezone=\"UTC\"")));
    assert_eq!(
        summaries(&rig, "2026-01-12T00:00:00Z", "2026-01-20T00:00:00Z"),
        [
            "Review 2026-01-13T09:00:00Z",
            "Offsite 2026-01-14",
            "Weekly 2026-01-15T09:00:00Z"
        ]
    );

    // Incremental: the saved delta link is followed as it is.
    rig.http.push(
        200,
        &json!({"value": [
            {"id": "e1", "@removed": {"reason": "deleted"}},
            graph_event("oc1", "Weekly (moved)", "2026-01-15T10:00:00", "2026-01-15T10:30:00"),
        ], "@odata.deltaLink": delta_link("d2")}),
    );
    rig.service.sync_all().await;
    assert_eq!(
        rig.http.url(rig.http.requests().len() - 1),
        delta_link("d1")
    );
    assert_eq!(
        summaries(&rig, "2026-01-12T00:00:00Z", "2026-01-20T00:00:00Z"),
        ["Offsite 2026-01-14", "Weekly (moved) 2026-01-15T10:00:00Z"]
    );
}

#[tokio::test]
async fn a_graph_holiday_series_lists_each_day_once_with_its_title() {
    let rig = graph_rig().await;
    let master = json!({"id": "AQMkSERIES1", "subject": "Heilige Drei Könige",
        "type": "seriesMaster", "isAllDay": true,
        "start": {"dateTime": "2012-01-06T00:00:00.0000000", "timeZone": "UTC"},
        "end": {"dateTime": "2012-01-07T00:00:00.0000000", "timeZone": "UTC"},
        "location": {"displayName": "Deutschland"},
        "recurrence": {"pattern": {"type": "absoluteYearly", "interval": 1, "month": 1,
                                   "dayOfMonth": 6},
                       "range": {"type": "noEnd", "startDate": "2012-01-06"}}});
    // Graph's delta sends an occurrence of a series with only its id, type, times and series.
    let sparse = json!({"id": "AQMkOCC2027", "type": "occurrence",
        "seriesMasterId": "AQMkSERIES1",
        "start": {"dateTime": "2027-01-06T00:00:00.0000000", "timeZone": "UTC"},
        "end": {"dateTime": "2027-01-07T00:00:00.0000000", "timeZone": "UTC"}});
    rig.http.push(
        200,
        &json!({"value": [master, sparse], "@odata.deltaLink": delta_link("d1")}),
    );
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    assert_eq!(
        summaries(&rig, "2027-01-05T00:00:00Z", "2027-01-08T00:00:00Z"),
        ["Heilige Drei Könige 2027-01-06"]
    );
    let found = rig
        .service
        .search("heilige", utc("2026-12-20T00:00:00Z"))
        .expect("search");
    assert_eq!(found.occurrences.len(), 1);
    assert_eq!(found.occurrences[0].summary, "Heilige Drei Könige");
    assert!(found.occurrences[0].all_day);
    assert_eq!(found.occurrences[0].start, "2027-01-06");
}

#[tokio::test]
async fn a_graph_occurrence_without_its_series_is_still_listed() {
    let rig = graph_rig().await;
    let sparse = json!({"id": "AQMkOCC2027", "type": "occurrence",
        "seriesMasterId": "AQMkSERIES1",
        "start": {"dateTime": "2027-01-06T00:00:00.0000000", "timeZone": "UTC"},
        "end": {"dateTime": "2027-01-07T00:00:00.0000000", "timeZone": "UTC"}});
    rig.http.push(
        200,
        &json!({"value": [sparse], "@odata.deltaLink": delta_link("d1")}),
    );
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    let listed = summaries(&rig, "2027-01-05T00:00:00Z", "2027-01-08T00:00:00Z");
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert!(listed[0].ends_with("2027-01-06T00:00:00Z"), "{listed:?}");
}

#[tokio::test]
async fn a_graph_series_sent_stripped_is_named_from_the_series_read_once() {
    let rig = graph_rig().await;
    let stripped = |id: &str, day: &str| {
        json!({"id": id, "type": "occurrence", "seriesMasterId": "s1",
               "start": {"dateTime": format!("{day}T09:00:00.0000000"), "timeZone": "UTC"},
               "end": {"dateTime": format!("{day}T10:00:00.0000000"), "timeZone": "UTC"}})
    };
    rig.http.push(
        200,
        &json!({"value": [stripped("i1", "2026-01-13"), stripped("i2", "2026-01-20")],
                "@odata.deltaLink": delta_link("d1")}),
    );
    let mut master = graph_event("s1", "Weekly", "2026-01-13T09:00:00", "2026-01-13T10:00:00");
    master["type"] = json!("seriesMaster");
    rig.http.push(200, &master);
    let before = rig.http.requests().len();
    rig.service.sync_all().await;
    assert_eq!(rig.http.requests().len(), before + 3);
    assert!(rig.http.url(before + 1).contains("/calendarView?"));
    assert!(rig.http.url(before + 2).ends_with("/me/events/s1"));
    assert_eq!(
        summaries(&rig, "2026-01-12T00:00:00Z", "2026-01-22T00:00:00Z"),
        ["Weekly 2026-01-13T09:00:00Z", "Weekly 2026-01-20T09:00:00Z"]
    );
}

#[tokio::test]
async fn an_expired_graph_delta_link_falls_back_to_the_full_window() {
    let rig = graph_rig().await;
    rig.http.push(
        200,
        &json!({"value": [graph_event("e1", "Old", "2026-01-13T09:00:00", "2026-01-13T10:00:00")],
                "@odata.deltaLink": delta_link("d1")}),
    );
    rig.service.sync_all().await;
    let before = rig.http.requests().len();
    rig.http.push(
        410,
        &json!({"error": {"code": "syncStateNotFound", "message": "gone"}}),
    );
    rig.http.push(
        200,
        &json!({"value": [graph_event("e2", "New", "2026-01-14T09:00:00", "2026-01-14T10:00:00")],
                "@odata.deltaLink": delta_link("d9")}),
    );
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    assert_eq!(rig.http.url(before), delta_link("d1"));
    assert!(rig.http.url(before + 1).contains("startDateTime="));
    assert_eq!(
        summaries(&rig, "2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"),
        ["New 2026-01-14T09:00:00Z"]
    );
}

#[tokio::test]
async fn graph_links_to_other_hosts_are_not_followed() {
    let rig = graph_rig().await;
    rig.http.push(
        200,
        &json!({"value": [], "@odata.nextLink": "https://evil.example/steal?x=1"}),
    );
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Server));
    assert_eq!(rig.http.requests().len(), 2);
    rig.http.push(
        200,
        &json!({"value": [], "@odata.nextLink": "http://graph.microsoft.com/v1.0/x"}),
    );
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Server));
}

#[tokio::test]
async fn a_google_event_can_be_created_with_a_meet_call() {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http.push(200, &json!({"items": []}));
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();
    rig.http.push(
        200,
        &json!({"id": "call1", "etag": "\"c1\"", "summary": "Call",
                "hangoutLink": "https://meet.google.com/abc-defg-hij",
                "start": berlin("2026-01-13T10:00:00+01:00"),
                "end": berlin("2026-01-13T11:00:00+01:00")}),
    );
    let mut call = draft("Call", None);
    call.online_meeting = Some(true);
    rig.service
        .create_event(&calendar, &call)
        .await
        .expect("create");
    let at = rig.http.requests().len() - 1;
    assert!(rig
        .http
        .url(at)
        .ends_with("/events?conferenceDataVersion=1"));
    let request = &rig.http.body(at)["conferenceData"]["createRequest"];
    assert_eq!(request["conferenceSolutionKey"]["type"], "hangoutsMeet");
    assert!(request["requestId"]
        .as_str()
        .is_some_and(|id| !id.is_empty()));
    let link = rig
        .service
        .events(utc("2026-01-13T00:00:00Z"), utc("2026-01-14T00:00:00Z"))
        .expect("events")
        .occurrences
        .into_iter()
        .find(|event| event.summary == "Call")
        .and_then(|event| event.url);
    assert_eq!(
        link.as_deref(),
        Some("https://meet.google.com/abc-defg-hij")
    );

    // Without the switch nothing about a call is sent.
    rig.http.push(
        200,
        &json!({"id": "plain1", "summary": "Plain",
                "start": berlin("2026-01-13T12:00:00+01:00"),
                "end": berlin("2026-01-13T13:00:00+01:00")}),
    );
    rig.service
        .create_event(&calendar, &draft("Plain", None))
        .await
        .expect("create");
    let at = rig.http.requests().len() - 1;
    assert!(rig.http.url(at).ends_with("/events"));
    assert_eq!(rig.http.body(at)["conferenceData"], Value::Null);
}

#[tokio::test]
async fn a_microsoft_event_can_be_created_as_an_online_meeting() {
    let rig = graph_rig().await;
    rig.http.push(
        200,
        &json!({"value": [], "@odata.deltaLink": delta_link("d1")}),
    );
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();
    rig.http.push(
        201,
        &graph_event(
            "call1",
            "Call",
            "2026-01-13T09:00:00",
            "2026-01-13T10:00:00",
        ),
    );
    let mut call = draft("Call", None);
    call.online_meeting = Some(true);
    rig.service
        .create_event(&calendar, &call)
        .await
        .expect("create");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.body(at)["isOnlineMeeting"], true);
    assert_eq!(rig.http.body(at)["onlineMeetingProvider"], Value::Null);
}

#[tokio::test]
async fn graph_writes_create_update_and_delete_events() {
    let rig = graph_rig().await;
    rig.http.push(
        200,
        &json!({"value": [], "@odata.deltaLink": delta_link("d1")}),
    );
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();

    rig.http.push(
        201,
        &graph_event(
            "new1",
            "Planning",
            "2026-01-13T09:00:00",
            "2026-01-13T10:00:00",
        ),
    );
    let created = rig
        .service
        .create_event(&calendar, &draft("Planning", None))
        .await
        .expect("create");
    assert_eq!(created.uid, "new1");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Post);
    assert_eq!(rig.http.url(at), format!("{GRAPH_CAL}/events"));
    let body = rig.http.body(at);
    assert_eq!(body["subject"], "Planning");
    assert_eq!(body["start"]["timeZone"], "Europe/Berlin");
    assert_eq!(body["isReminderOn"], true);
    assert_eq!(body["reminderMinutesBeforeStart"], 10);
    assert_eq!(body["recurrence"], Value::Null);
    assert_eq!(
        summaries(&rig, "2026-01-13T00:00:00Z", "2026-01-14T00:00:00Z").len(),
        1
    );

    rig.http.push(
        200,
        &graph_event(
            "new1",
            "Planning 2",
            "2026-01-13T09:00:00",
            "2026-01-13T10:00:00",
        ),
    );
    rig.service
        .update_event(&calendar, "new1", &draft("Planning 2", None))
        .await
        .expect("update");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Patch);
    assert_eq!(
        rig.http.url(at),
        "https://graph.microsoft.com/v1.0/me/events/new1"
    );
    assert!(rig.http.body(at).get("recurrence").is_none());
    assert_eq!(
        summaries(&rig, "2026-01-13T00:00:00Z", "2026-01-14T00:00:00Z"),
        ["Planning 2 2026-01-13T09:00:00Z"]
    );

    // A new series is sent as a Graph pattern and read back by the next
    // delta (the master itself is never cached).
    let mut master = graph_event(
        "series1",
        "Weekly",
        "2026-01-13T09:00:00",
        "2026-01-13T10:00:00",
    );
    master["type"] = json!("seriesMaster");
    master["recurrence"] = json!({
        "pattern": {"type": "weekly", "interval": 1, "daysOfWeek": ["tuesday"]},
        "range": {"type": "noEnd", "startDate": "2026-01-13"}});
    rig.http.push(201, &master);
    rig.http.push(
        200,
        &json!({"value": [
            graph_event("i1", "Weekly", "2026-01-20T09:00:00", "2026-01-20T10:00:00")],
            "@odata.deltaLink": delta_link("d2")}),
    );
    let series = rig
        .service
        .create_event(&calendar, &draft("Weekly", Some("FREQ=WEEKLY;BYDAY=TU")))
        .await
        .expect("series");
    assert_eq!(series.uid, "series1");
    let at = rig.http.requests().len() - 2;
    assert_eq!(rig.http.body(at)["recurrence"]["pattern"]["type"], "weekly");
    assert_eq!(
        rig.http.body(at)["recurrence"]["pattern"]["daysOfWeek"],
        json!(["tuesday"])
    );
    let listed = summaries(&rig, "2026-01-19T00:00:00Z", "2026-01-21T00:00:00Z");
    assert_eq!(listed, ["Weekly 2026-01-20T09:00:00Z"]);

    rig.http.push(204, &Value::Null);
    rig.service
        .delete_event(&calendar, "new1")
        .await
        .expect("delete");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Delete);
    assert!(summaries(&rig, "2026-01-13T00:00:00Z", "2026-01-14T00:00:00Z").is_empty());

    // Deleting an occurrence on a single event answers NotFound.
    let result = rig
        .service
        .delete_occurrence(&calendar, "i1", "2026-01-20T09:00:00Z")
        .await;
    assert_eq!(result.unwrap_err(), CalendarError::NotFound);
}

#[tokio::test]
async fn graph_occurrences_are_changed_one_by_one_or_as_their_series() {
    let rig = graph_rig().await;
    let mut i1 = graph_event(
        "i1",
        "Standup",
        "2026-01-20T09:00:00",
        "2026-01-20T09:30:00",
    );
    i1["type"] = json!("occurrence");
    i1["seriesMasterId"] = json!("s1");
    i1["originalStart"] = json!("2026-01-20T09:00:00Z");

    let mut i2 = graph_event(
        "i2",
        "Standup",
        "2026-01-27T09:00:00",
        "2026-01-27T09:30:00",
    );
    i2["type"] = json!("occurrence");
    i2["seriesMasterId"] = json!("s1");
    i2["originalStart"] = json!("2026-01-27T09:00:00Z");

    rig.http.push(
        200,
        &json!({"value": [i1, i2], "@odata.deltaLink": delta_link("d1")}),
    );
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();

    let listed = rig
        .service
        .events(utc("2026-01-19T00:00:00Z"), utc("2026-01-29T00:00:00Z"))
        .expect("events");
    assert_eq!(listed.occurrences.len(), 2);
    assert!(listed
        .occurrences
        .iter()
        .all(|o| o.uid == "s1" && o.recurring));
    assert_eq!(
        listed.occurrences[0].recurrence_id.as_deref(),
        Some("2026-01-20T09:00:00Z")
    );
    assert_eq!(
        listed.occurrences[1].recurrence_id.as_deref(),
        Some("2026-01-27T09:00:00Z")
    );

    let mut updated_i1 = graph_event(
        "i1",
        "Standup (one)",
        "2026-01-20T09:00:00",
        "2026-01-20T09:30:00",
    );
    updated_i1["type"] = json!("exception");
    updated_i1["seriesMasterId"] = json!("s1");
    updated_i1["originalStart"] = json!("2026-01-20T09:00:00Z");
    rig.http.push(200, &updated_i1);

    let mut one_draft = draft("Standup (one)", None);
    one_draft.start = "2026-01-20T09:00:00Z".to_owned();
    one_draft.end = "2026-01-20T09:30:00Z".to_owned();
    one_draft.tzid = None;
    rig.service
        .update_occurrence(&calendar, "s1", "2026-01-20T09:00:00Z", &one_draft)
        .await
        .expect("update occurrence");

    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Patch);
    assert_eq!(
        rig.http.url(at),
        "https://graph.microsoft.com/v1.0/me/events/i1"
    );
    assert!(rig.http.body(at).get("recurrence").is_none());

    let after_one = rig
        .service
        .events(utc("2026-01-19T00:00:00Z"), utc("2026-01-29T00:00:00Z"))
        .expect("events");
    assert_eq!(after_one.occurrences[0].summary, "Standup (one)");
    assert_eq!(after_one.occurrences[1].summary, "Standup");

    rig.http.push(204, &Value::Null);
    rig.service
        .delete_occurrence(&calendar, "s1", "2026-01-27T09:00:00Z")
        .await
        .expect("delete occurrence");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Delete);
    assert_eq!(
        rig.http.url(at),
        "https://graph.microsoft.com/v1.0/me/events/i2"
    );

    rig.http.push(200, &Value::Null);
    let mut refreshed_i1 = updated_i1.clone();
    refreshed_i1["subject"] = json!("Standup (series)");
    rig.http.push(
        200,
        &json!({"value": [refreshed_i1], "@odata.deltaLink": delta_link("d2")}),
    );
    let mut series_draft = draft("Standup (series)", None);
    series_draft.start = "2026-01-20T09:00:00Z".to_owned();
    series_draft.end = "2026-01-20T09:30:00Z".to_owned();
    series_draft.tzid = None;
    rig.service
        .update_event(&calendar, "s1", &series_draft)
        .await
        .expect("update series");
    let patch_at = rig.http.requests().len() - 2;
    assert_eq!(rig.http.requests()[patch_at].method, Method::Patch);
    assert_eq!(
        rig.http.url(patch_at),
        "https://graph.microsoft.com/v1.0/me/events/s1"
    );
    let patch_body = rig.http.body(patch_at);
    assert_eq!(patch_body["subject"], "Standup (series)");
    assert!(patch_body.get("start").is_none());
    assert!(patch_body.get("end").is_none());
    assert!(patch_body.get("recurrence").is_none());

    let before_bad = rig.http.requests().len();
    let mut bad_times = series_draft.clone();
    bad_times.start = "2026-01-21T09:00:00Z".to_owned();
    bad_times.end = "2026-01-21T09:30:00Z".to_owned();
    assert_eq!(
        rig.service
            .update_event(&calendar, "s1", &bad_times)
            .await
            .unwrap_err(),
        CalendarError::Unsupported
    );
    assert_eq!(rig.http.requests().len(), before_bad);

    rig.http.push(204, &Value::Null);
    rig.service
        .delete_event(&calendar, "s1")
        .await
        .expect("delete series");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[at].method, Method::Delete);
    assert_eq!(
        rig.http.url(at),
        "https://graph.microsoft.com/v1.0/me/events/s1"
    );
    assert!(rig
        .service
        .events(utc("2026-01-19T00:00:00Z"), utc("2026-01-29T00:00:00Z"))
        .expect("events")
        .occurrences
        .is_empty());
}

/// A date of the series `s1`. A moved one (`exception`) comes without its
/// original start, as the delta sends it.
fn series_date(id: &str, kind: &str, day: &str) -> Value {
    let mut event = graph_event(
        id,
        "Standup",
        &format!("{day}T09:00:00"),
        &format!("{day}T09:30:00"),
    );
    event["type"] = json!(kind);
    event["seriesMasterId"] = json!("s1");
    if kind == "occurrence" {
        event["originalStart"] = json!(format!("{day}T09:00:00Z"));
    }
    event
}

/// An Outlook calendar with a series of two dates, one of them moved since the
/// first read, and a single event. The move is named only by the id.
async fn graph_rig_with_a_moved_date() -> Rig {
    let rig = graph_rig().await;
    let single = graph_event(
        "one",
        "Dentist",
        "2026-01-22T09:00:00",
        "2026-01-22T10:00:00",
    );
    rig.http.push(
        200,
        &json!({"value": [series_date("i1", "occurrence", "2026-01-20"),
                          series_date("e1", "occurrence", "2026-01-27"), single],
                "@odata.deltaLink": delta_link("d0")}),
    );
    rig.service.sync_all().await;
    rig.http.push(
        200,
        &json!({"value": [{"id": "e1"}], "@odata.deltaLink": delta_link("d1")}),
    );
    rig.http
        .push(200, &series_date("e1", "exception", "2026-01-28"));
    rig.service.sync_all().await;
    let last = rig.http.url(rig.http.requests().len() - 1);
    assert!(last.ends_with("/me/events/e1"), "{last}");
    assert_eq!(
        january(&rig),
        [
            "Standup 2026-01-20T09:00:00Z",
            "Dentist 2026-01-22T09:00:00Z",
            "Standup 2026-01-28T09:00:00Z"
        ]
    );
    rig
}

#[tokio::test]
async fn a_moved_graph_date_keeps_its_place_in_the_series() {
    let rig = graph_rig_with_a_moved_date().await;
    let listed = rig
        .service
        .events(utc("2026-01-28T00:00:00Z"), utc("2026-01-29T00:00:00Z"))
        .expect("events")
        .occurrences;
    assert_eq!(listed[0].uid, "s1");
    assert_eq!(
        listed[0].recurrence_id.as_deref(),
        Some("2026-01-27T09:00:00Z")
    );
}

#[tokio::test]
async fn graph_changes_named_only_by_id_are_read() {
    let rig = graph_rig_with_a_moved_date().await;
    let stripped = json!({"value": [{"id": "new", "type": "singleInstance", "start": null,
                                      "end": null, "attendees": null},
                                     {"id": "s1"}, {"id": "one"}],
                          "@odata.deltaLink": delta_link("d2")});
    // While the server is busy nothing changes and the same link is asked again.
    rig.http.push(200, &stripped);
    rig.http.push(503, &Value::Null);
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Server));
    assert_eq!(january(&rig).len(), 3);

    let before = rig.http.requests().len();
    rig.http.push(200, &stripped);
    rig.http.push(
        200,
        &graph_event("new", "Lunch", "2026-01-23T12:00:00", "2026-01-23T13:00:00"),
    );
    let mut series = graph_event(
        "s1",
        "Standup",
        "2026-01-20T09:00:00",
        "2026-01-20T09:30:00",
    );
    series["type"] = json!("seriesMaster");
    series["recurrence"] = json!({
        "pattern": {"type": "weekly", "interval": 1, "daysOfWeek": ["tuesday"]},
        "range": {"type": "numbered", "startDate": "2026-01-20", "numberOfOccurrences": 2}});
    rig.http.push(200, &series);
    rig.http
        .push(404, &json!({"error": {"code": "ErrorItemNotFound"}}));
    rig.service.sync_all().await;
    assert_eq!(rig.http.url(before), delta_link("d1"));
    assert_eq!(
        january(&rig),
        [
            "Standup 2026-01-20T09:00:00Z",
            "Lunch 2026-01-23T12:00:00Z",
            "Standup 2026-01-28T09:00:00Z"
        ]
    );
}

#[tokio::test]
async fn many_graph_changes_named_only_by_id_are_read_as_the_whole_window() {
    let rig = graph_rig_with_a_moved_date().await;
    let many: Vec<Value> = (0..65).map(|n| json!({"id": format!("n{n}")})).collect();
    rig.http.push(
        200,
        &json!({"value": many, "@odata.deltaLink": delta_link("d2")}),
    );
    rig.http.push(
        200,
        &json!({"value": [graph_event("n0", "Lunch", "2026-01-23T12:00:00", "2026-01-23T13:00:00")],
                "@odata.deltaLink": delta_link("d3")}),
    );
    let before = rig.http.requests().len();
    rig.service.sync_all().await;
    assert_eq!(rig.http.requests().len(), before + 3);
    assert_eq!(january(&rig), ["Lunch 2026-01-23T12:00:00Z"]);
}

fn january(rig: &Rig) -> Vec<String> {
    summaries(rig, "2026-01-12T00:00:00Z", "2026-01-30T00:00:00Z")
}

#[tokio::test]
async fn deleting_a_graph_series_also_drops_a_date_moved_before() {
    let rig = graph_rig_with_a_moved_date().await;
    let calendar = rig.service.calendars()[0].id.clone();
    let before = rig.http.requests().len();
    rig.http.push(204, &Value::Null);
    rig.service
        .delete_event(&calendar, "s1")
        .await
        .expect("delete series");
    assert_eq!(rig.http.requests().len(), before + 1);
    assert_eq!(january(&rig), ["Dentist 2026-01-22T09:00:00Z"]);
}

#[tokio::test]
async fn a_graph_series_deleted_elsewhere_also_drops_a_date_moved_before() {
    let rig = graph_rig_with_a_moved_date().await;
    rig.http.push(
        200,
        &json!({"value": [{"id": "i1", "@removed": {"reason": "deleted"}}],
                "@odata.deltaLink": delta_link("d2")}),
    );
    rig.http
        .push(404, &json!({"error": {"code": "ErrorItemNotFound"}}));
    rig.service.sync_all().await;
    let last = rig.http.url(rig.http.requests().len() - 1);
    assert!(last.ends_with("/me/events/s1"), "{last}");
    assert_eq!(january(&rig), ["Dentist 2026-01-22T09:00:00Z"]);
}

#[tokio::test]
async fn one_graph_date_deleted_elsewhere_leaves_the_rest_of_its_series() {
    let removed = json!({"value": [{"id": "i1", "@removed": {"reason": "deleted"}}],
                         "@odata.deltaLink": delta_link("d2")});
    // The series is still there, or the server gives no clear answer.
    for (status, body) in [
        (200, series_date("s1", "seriesMaster", "2026-01-20")),
        (503, Value::Null),
    ] {
        let rig = graph_rig_with_a_moved_date().await;
        rig.http.push(200, &removed);
        rig.http.push(status, &body);
        rig.service.sync_all().await;
        assert_eq!(january(&rig).len(), 2, "{status}");
    }
}

#[tokio::test]
async fn a_full_graph_read_keeps_an_event_the_first_delta_leaves_out() {
    let rig = graph_rig().await;
    rig.http.only_in_window.lock().unwrap().push(graph_event(
        "one",
        "Dentist",
        "2026-01-22T09:00:00",
        "2026-01-22T10:00:00",
    ));
    rig.http.push(
        200,
        &json!({"value": [], "@odata.deltaLink": delta_link("d1")}),
    );
    rig.service.sync_all().await;
    assert_eq!(january(&rig), ["Dentist 2026-01-22T09:00:00Z"]);
    // The next sync goes on from the link the delta gave.
    rig.http.push(
        200,
        &json!({"value": [], "@odata.deltaLink": delta_link("d2")}),
    );
    rig.service.sync_all().await;
    let last = rig.http.url(rig.http.requests().len() - 1);
    assert_eq!(last, delta_link("d1"));
    assert_eq!(january(&rig).len(), 1);
}

#[test]
fn a_graph_exception_without_original_start_belongs_to_its_series() {
    let mut exc = graph_event(
        "e1",
        "Exception",
        "2026-01-20T10:00:00",
        "2026-01-20T11:00:00",
    );
    exc["type"] = json!("exception");
    exc["seriesMasterId"] = json!("s1");
    let Some(Item::Event { event, .. }) = graph::parse_event(&exc) else {
        panic!("event");
    };
    assert_eq!(event.uid, "s1");
    assert_eq!(event.recurrence_id, Some(event.start));
}

#[test]
fn provider_dates_outside_1_to_9999_are_rejected_without_panicking() {
    for (year_date, year_dt) in [
        ("0000-01-01", "0000-01-01T00:00:00"),
        ("10000-01-01", "10000-01-01T00:00:00"),
        (
            &format!("{}-01-01", i32::MAX),
            &format!("{}-01-01T00:00:00", i32::MAX),
        ),
    ] {
        assert!(google::parse_event(&json!({
            "id": "g1",
            "start": {"date": year_date},
            "end": {"date": year_date}
        }))
        .is_none());
        assert!(google::parse_event(&json!({
            "id": "g2",
            "start": {"dateTime": format!("{year_dt}Z")},
            "end": {"dateTime": format!("{year_dt}Z")}
        }))
        .is_none());
        assert!(graph::parse_event(&json!({
            "id": "m1",
            "type": "singleInstance",
            "isAllDay": false,
            "start": {"dateTime": format!("{year_dt}.0000000"), "timeZone": "UTC"},
            "end": {"dateTime": format!("{year_dt}.0000000"), "timeZone": "UTC"}
        }))
        .is_none());
        assert!(graph::parse_event(&json!({
            "id": "m2",
            "type": "singleInstance",
            "isAllDay": true,
            "start": {"dateTime": format!("{year_dt}.0000000"), "timeZone": "UTC"},
            "end": {"dateTime": format!("{year_dt}.0000000"), "timeZone": "UTC"}
        }))
        .is_none());
    }
}

#[tokio::test]
async fn unchanged_long_notes_are_omitted_from_google_and_graph_patches() {
    let long_notes = "a".repeat(150_000);

    // Google: 150,000-byte description is clipped to 100,000 bytes on sync;
    // editing only the title sends no `description` field.
    let google = google_rig().await;
    google.http.push(
        200,
        &json!({"items": [{
            "id": "g1",
            "summary": "Long",
            "description": long_notes,
            "etag": "\"e1\"",
            "start": berlin("2026-01-13T10:00:00+01:00"),
            "end": berlin("2026-01-13T11:00:00+01:00")
        }], "nextSyncToken": "s1"}),
    );
    google.service.sync_all().await;
    let g_cal = google.service.calendars()[0].id.clone();
    let g_occ = google
        .service
        .events(utc("2026-01-12T00:00:00Z"), utc("2026-01-14T00:00:00Z"))
        .expect("events")
        .occurrences
        .remove(0);
    assert_eq!(g_occ.description.len(), 100_000);

    google.http.push(
        200,
        &json!({
            "id": "g1",
            "summary": "Long (renamed)",
            "description": long_notes,
            "etag": "\"e2\"",
            "start": berlin("2026-01-13T10:00:00+01:00"),
            "end": berlin("2026-01-13T11:00:00+01:00")
        }),
    );
    let mut g_draft = draft("Long (renamed)", None);
    g_draft.description = g_occ.description.clone();
    google
        .service
        .update_event(&g_cal, "g1", &g_draft)
        .await
        .expect("google update");
    let at = google.http.requests().len() - 1;
    assert_eq!(google.http.requests()[at].method, Method::Patch);
    assert!(google.http.body(at).get("description").is_none());

    // Microsoft Graph: same for a single event.
    let graph = graph_rig().await;
    let mut m1 = graph_event("m1", "Long", "2026-01-13T09:00:00", "2026-01-13T10:00:00");
    m1["body"] = json!({"contentType": "text", "content": long_notes});
    graph.http.push(
        200,
        &json!({"value": [m1], "@odata.deltaLink": delta_link("d1")}),
    );
    graph.service.sync_all().await;
    let m_cal = graph.service.calendars()[0].id.clone();
    let m_occ = graph
        .service
        .events(utc("2026-01-12T00:00:00Z"), utc("2026-01-14T00:00:00Z"))
        .expect("events")
        .occurrences
        .remove(0);
    assert_eq!(m_occ.description.len(), 100_000);

    let mut m1_updated = graph_event(
        "m1",
        "Long (renamed)",
        "2026-01-13T09:00:00",
        "2026-01-13T10:00:00",
    );
    m1_updated["body"] = json!({"contentType": "text", "content": long_notes});
    graph.http.push(200, &m1_updated);
    let mut m_draft = draft("Long (renamed)", None);
    m_draft.description = m_occ.description.clone();
    graph
        .service
        .update_event(&m_cal, "m1", &m_draft)
        .await
        .expect("graph update");
    let at = graph.http.requests().len() - 1;
    assert_eq!(graph.http.requests()[at].method, Method::Patch);
    assert!(graph.http.body(at).get("body").is_none());
}

// -- accounts and persistence -------------------------------------------------------

#[tokio::test]
async fn removing_an_oauth_account_signs_it_out() {
    let rig = google_rig().await;
    let id = rig.service.accounts()[0].id.clone();
    rig.service
        .remove_account_and_session(&id)
        .await
        .expect("removed");
    assert!(rig.service.accounts().is_empty());
    assert_eq!(rig.tokens.signed_out.lock().unwrap().as_slice(), [id]);
}

// -- sign-in failed and signing in again (T-779) --------------------------------------

#[tokio::test]
async fn a_refused_sign_in_marks_the_account_until_a_request_succeeds() {
    let rig = google_rig().await;
    let id = rig.service.accounts()[0].id.clone();
    assert!(rig.service.sign_in_failed().is_empty());

    // The refresh token is dead: every calendar of the account is refused.
    *rig.tokens.fail.lock().unwrap() = Some(OAuthError::SignInRequired);
    rig.service.sync_all().await;
    assert_eq!(rig.service.sign_in_failed(), std::slice::from_ref(&id));

    // Offline says nothing about the sign-in: the mark stays.
    *rig.tokens.fail.lock().unwrap() = Some(OAuthError::Offline);
    rig.service.sync_all().await;
    assert_eq!(rig.service.sign_in_failed(), std::slice::from_ref(&id));

    // A refresh the server accepts clears it.
    *rig.tokens.fail.lock().unwrap() = None;
    rig.http
        .push(200, &json!({"items": [], "nextSyncToken": "S1"}));
    rig.http
        .push(200, &json!({"items": [], "nextSyncToken": "S2"}));
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    assert!(rig.service.sign_in_failed().is_empty());
}

#[tokio::test]
async fn a_refused_change_marks_the_account_and_removing_it_clears_the_mark() {
    let rig = google_rig().await;
    let id = rig.service.accounts()[0].id.clone();
    let calendar = rig.service.calendars()[0].id.clone();
    *rig.tokens.fail.lock().unwrap() = Some(OAuthError::Rejected);
    let saved = rig
        .service
        .create_event(&calendar, &draft("Lunch", None))
        .await;
    assert_eq!(saved.unwrap_err(), CalendarError::Unauthorized);
    assert_eq!(rig.service.sign_in_failed(), std::slice::from_ref(&id));
    rig.service
        .remove_account_and_session(&id)
        .await
        .expect("removed");
    assert!(rig.service.sign_in_failed().is_empty());
}

#[tokio::test]
async fn signing_in_again_replaces_the_token_and_clears_the_mark() {
    let rig = google_rig().await;
    let id = rig.service.accounts()[0].id.clone();
    *rig.tokens.fail.lock().unwrap() = Some(OAuthError::SignInRequired);
    rig.service.sync_all().await;
    assert_eq!(rig.service.sign_in_failed(), std::slice::from_ref(&id));
    *rig.tokens.fail.lock().unwrap() = None;

    let mut fresh = grant(Provider::Google, vec![Purpose::Calendar]);
    fresh.account_email = Some("ANN@example.com".to_owned());
    fresh.config.client_id = "client-2".to_owned();
    let account = rig
        .service
        .sign_in_again(&id, &fresh)
        .await
        .expect("signed in");
    assert_eq!(account.id, id);
    // The new client is kept with the account, durably.
    assert_eq!(
        account.oauth,
        Some(CalendarOAuthV1 {
            client_id: "client-2".to_owned(),
            tenant: None
        })
    );
    assert_eq!(rig.service.accounts()[0], account);
    assert_eq!(
        rig.tokens
            .adopted
            .lock()
            .unwrap()
            .last()
            .map(String::as_str),
        Some(id.as_str())
    );
    assert!(rig.service.sign_in_failed().is_empty());
    assert!(rig.tokens.signed_out.lock().unwrap().is_empty());
}

#[tokio::test]
async fn signing_in_again_refuses_another_account_provider_or_purpose() {
    let rig = google_rig().await;
    let id = rig.service.accounts()[0].id.clone();
    let adopted = || rig.tokens.adopted.lock().unwrap().len();
    let before = adopted();

    let mut someone_else = grant(Provider::Google, vec![Purpose::Calendar]);
    someone_else.account_email = Some("bob@example.com".to_owned());
    let microsoft = grant(Provider::Microsoft, vec![Purpose::Calendar]);
    let mail_only = grant(Provider::Google, vec![Purpose::Mail]);
    for refused in [&someone_else, &microsoft, &mail_only] {
        assert_eq!(
            rig.service.sign_in_again(&id, refused).await.unwrap_err(),
            CalendarError::InvalidInput
        );
    }
    let unknown = rig
        .service
        .sign_in_again(
            "no-such-account",
            &grant(Provider::Google, vec![Purpose::Calendar]),
        )
        .await;
    assert_eq!(unknown.unwrap_err(), CalendarError::NotFound);
    let mut malformed = grant(Provider::Google, vec![Purpose::Calendar]);
    malformed.config.client_id = "has space".to_owned();
    assert_eq!(
        rig.service
            .sign_in_again(&id, &malformed)
            .await
            .unwrap_err(),
        CalendarError::InvalidInput
    );
    // Nothing was stored for any refused grant.
    assert_eq!(adopted(), before);
}

#[tokio::test]
async fn a_feed_has_no_sign_in_to_fail_or_renew() {
    const FEED: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Feed\r\n\
BEGIN:VEVENT\r\nUID:f1@x\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20260101\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";
    let rig = rig();
    rig.http
        .queue
        .lock()
        .unwrap()
        .push_back(response(200, &[], FEED));
    let feed = rig
        .service
        .add_subscription("https://example.com/feed.ics", "Feed")
        .await
        .expect("feed");
    rig.http.push(401, &json!({}));
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Unauthorized));
    assert!(rig.service.sign_in_failed().is_empty());
    let renewed = rig
        .service
        .sign_in_again(&feed.id, &grant(Provider::Google, vec![Purpose::Calendar]))
        .await;
    assert_eq!(renewed.unwrap_err(), CalendarError::InvalidInput);
}

#[tokio::test]
async fn oauth_accounts_without_a_token_port_are_unsupported() {
    let service = CalendarService::new(
        Arc::new(Script::default()),
        Arc::new(MemoryStorage::default()),
        Arc::new(MemorySecrets::default()),
    )
    .expect("service");
    let result = service
        .add_oauth_account(&grant(Provider::Google, vec![Purpose::Calendar]), None)
        .await;
    assert_eq!(result.unwrap_err(), CalendarError::Unsupported);
}

#[test]
fn oauth_accounts_survive_the_database_round_trip() {
    let dir = tempfile::tempdir().expect("dir");
    let storage = StoreCalendar::new(
        Arc::new(zephium_store::SqliteStore::open(dir.path()).expect("store")),
        None,
    );
    let account =
        |id: &str, kind, tenant: Option<&str>, username: Option<&str>| CalendarAccountV1 {
            id: id.to_owned(),
            kind,
            name: "n".to_owned(),
            server_url: "https://example.org/".to_owned(),
            username: username.map(str::to_owned),
            oauth: matches!(
                kind,
                CalendarAccountKindV1::Google | CalendarAccountKindV1::Microsoft
            )
            .then(|| CalendarOAuthV1 {
                client_id: "client-1".to_owned(),
                tenant: tenant.map(str::to_owned),
            }),
        };
    let state = StoredState {
        version: 1,
        accounts: vec![
            account(
                "A1",
                CalendarAccountKindV1::Google,
                None,
                Some("ann@example.com"),
            ),
            account("A2", CalendarAccountKindV1::Microsoft, Some("common"), None),
            account("A3", CalendarAccountKindV1::Caldav, None, Some("ann")),
        ],
        calendars: Vec::new(),
    };
    storage.save(&state).expect("save");
    assert_eq!(CalendarStorage::load(&storage).expect("load"), state);
}

// -- invitation provider calls -------------------------------------------------

const GOOGLE_INVITE_REQUEST: &str = "BEGIN:VCALENDAR\r\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\r\nVERSION:2.0\r\n\
CALSCALE:GREGORIAN\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nDTSTART:20260121T090000Z\r\n\
DTEND:20260121T093000Z\r\nDTSTAMP:20260110T080000Z\r\nORGANIZER;CN=Dana:mailto:dana@gmail.example\r\n\
UID:gcal123@google.com\r\n\
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION;RSVP=TRUE;CN=ann@example.com;X-NUM-GUESTS=0:mailto:ann@example.com\r\n\
ATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=ACCEPTED;RSVP=TRUE;CN=Dana;X-NUM-GUESTS=0:mailto:dana@gmail.example\r\n\
CREATED:20260101T000000Z\r\nDESCRIPTION:Join at https://meet.example/abc\r\nLAST-MODIFIED:20260110T080000Z\r\n\
LOCATION:\r\nSEQUENCE:0\r\nSTATUS:CONFIRMED\r\nSUMMARY:Sync\r\nTRANSP:OPAQUE\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

#[tokio::test]
async fn google_invitation_calls_find_import_and_respond() {
    let rig = rig();
    let tokens: Arc<dyn TokenSessions> = rig.tokens.clone();
    let config = ClientConfig {
        provider: Provider::Google,
        client_id: "client-1".into(),
        tenant: None,
    };
    let api = crate::provider::Api {
        http: rig.http.as_ref(),
        tokens: &tokens,
        account_id: "a1",
        config: &config,
    };
    let cal = "https://www.googleapis.com/calendar/v3/calendars/ann%40example.com";

    rig.http.push(200, &json!({"items": []}));
    assert_eq!(
        google::find_by_ical_uid(&api, cal, "gcal123@google.com")
            .await
            .expect("empty lookup"),
        None
    );
    let req0 = &rig.http.requests()[0];
    assert_eq!(req0.method, Method::Get);
    assert!(req0
        .url
        .query_pairs()
        .any(|(k, v)| k == "iCalUID" && v == "gcal123@google.com"));

    rig.http.push(200, &json!({"items": [{"id": "g1"}]}));
    assert_eq!(
        google::find_by_ical_uid(&api, cal, "gcal123@google.com")
            .await
            .expect("found lookup"),
        Some("g1".to_owned())
    );

    let before = rig.http.requests().len();
    assert_eq!(
        google::find_by_ical_uid(&api, cal, "bad\nuid")
            .await
            .unwrap_err(),
        CalendarError::InvalidInput
    );
    assert_eq!(rig.http.requests().len(), before);

    let inv = crate::invite::parse(GOOGLE_INVITE_REQUEST.as_bytes()).expect("parse invite");
    let event = crate::invite::event_to_store(
        &inv,
        None,
        &["ann@example.com".to_owned()],
        crate::invite::Response::Accept,
    )
    .expect("event");
    let g2 = json!({
        "id": "g2",
        "summary": "Sync",
        "start": {"dateTime": "2026-01-21T09:00:00Z"},
        "end": {"dateTime": "2026-01-21T09:30:00Z"}
    });
    rig.http.push(200, &g2);
    let imported = google::import(&api, cal, &event).await.expect("import");
    assert_eq!(imported.len(), 1);
    match &imported[0] {
        Item::Event { href, .. } => assert_eq!(href, "g2"),
        other => panic!("expected Item::Event, got {other:?}"),
    }
    let imp_idx = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[imp_idx].method, Method::Post);
    assert!(rig
        .http
        .url(imp_idx)
        .ends_with("/ann%40example.com/events/import"));
    let imp_body = rig.http.body(imp_idx);
    assert_eq!(imp_body["iCalUID"], "gcal123@google.com");
    assert_eq!(imp_body["organizer"]["email"], "dana@gmail.example");
    assert!(imp_body["attendees"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["email"] == "ann@example.com" && a["responseStatus"] == "accepted"));

    rig.http.push(200, &g2);
    google::respond(
        &api,
        cal,
        "g1",
        "ann@example.com",
        crate::model::PartStat::Tentative,
    )
    .await
    .expect("respond");
    let resp_idx = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[resp_idx].method, Method::Patch);
    assert!(rig
        .http
        .url(resp_idx)
        .ends_with("/events/g1?sendUpdates=none"));
    assert_eq!(
        rig.http.body(resp_idx),
        json!({
            "attendeesOmitted": true,
            "attendees": [{
                "email": "ann@example.com",
                "responseStatus": "tentative"
            }]
        })
    );
}

#[tokio::test]
async fn graph_invitation_calls_find_and_respond() {
    let rig = rig();
    let tokens: Arc<dyn TokenSessions> = rig.tokens.clone();
    let config = ClientConfig {
        provider: Provider::Microsoft,
        client_id: "client-1".into(),
        tenant: None,
    };
    let api = crate::provider::Api {
        http: rig.http.as_ref(),
        tokens: &tokens,
        account_id: "a1",
        config: &config,
    };

    rig.http.push(200, &json!({"value": []}));
    assert_eq!(
        graph::find_by_ical_uid(&api, GRAPH_CAL, "o'brien@x")
            .await
            .expect("empty lookup"),
        None
    );
    let req0 = &rig.http.requests()[0];
    assert_eq!(req0.method, Method::Get);
    assert!(req0
        .url
        .query_pairs()
        .any(|(k, v)| k == "$filter" && v == "iCalUId eq 'o''brien@x'"));

    rig.http.push(200, &json!({"value": [{"id": "AAMk1"}]}));
    assert_eq!(
        graph::find_by_ical_uid(&api, GRAPH_CAL, "o'brien@x")
            .await
            .expect("found lookup"),
        Some("AAMk1".to_owned())
    );

    let before = rig.http.requests().len();
    assert_eq!(
        graph::find_by_ical_uid(&api, "https://graph.microsoft.com/v1.0/me/events", "uid")
            .await
            .unwrap_err(),
        CalendarError::InvalidInput
    );
    assert_eq!(rig.http.requests().len(), before);

    rig.http.push(202, &Value::Null);
    graph::respond(&api, "AAMk1", crate::model::PartStat::Tentative)
        .await
        .expect("respond");
    let resp_idx = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[resp_idx].method, Method::Post);
    assert_eq!(
        rig.http.url(resp_idx),
        "https://graph.microsoft.com/v1.0/me/events/AAMk1/tentativelyAccept"
    );
    assert_eq!(rig.http.body(resp_idx), json!({ "sendResponse": false }));

    let before = rig.http.requests().len();
    assert_eq!(
        graph::respond(&api, "AAMk1", crate::model::PartStat::NeedsAction)
            .await
            .unwrap_err(),
        CalendarError::InvalidInput
    );
    assert_eq!(rig.http.requests().len(), before);
}

const GOOGLE_INVITE_INSTANCE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:REQUEST\r\n\
BEGIN:VEVENT\r\nDTSTART:20260122T090000Z\r\nDTEND:20260122T093000Z\r\n\
RECURRENCE-ID:20260122T090000Z\r\nDTSTAMP:20260110T080000Z\r\n\
ORGANIZER;CN=Dana:mailto:dana@gmail.example\r\nUID:gcal123@google.com\r\n\
ATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:ann@example.com\r\n\
SEQUENCE:0\r\nSTATUS:CONFIRMED\r\nSUMMARY:Sync (one)\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

#[tokio::test]
async fn accepting_an_invitation_into_google_imports_it_or_answers_the_stored_copy() {
    use crate::invite::{DeclineMode, Response};
    use crate::service::CalendarInvitationActionV1;

    let rig = google_rig().await;
    let cal_id = rig
        .service
        .calendars()
        .into_iter()
        .find(|c| !c.read_only)
        .expect("writable cal")
        .id;
    let inv = crate::invite::parse(GOOGLE_INVITE_REQUEST.as_bytes()).expect("parse");
    let own = vec!["ann@example.com".to_owned()];

    // Not found -> GET with iCalUID then POST events/import, Created.
    let g2 = json!({
        "id": "g2",
        "summary": "Sync",
        "start": {"dateTime": "2026-01-21T09:00:00Z"},
        "end": {"dateTime": "2026-01-21T09:30:00Z"}
    });
    rig.http.push(200, &json!({"items": []}));
    rig.http.push(200, &g2);
    let reply = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("accept import");
    assert_eq!(reply.calendar_action, CalendarInvitationActionV1::Created);
    assert!(reply.ics.contains("METHOD:REPLY"));
    let reqs = rig.http.requests();
    assert_eq!(reqs[1].method, Method::Get);
    assert!(reqs[1]
        .url
        .query_pairs()
        .any(|(k, v)| k == "iCalUID" && v == "gcal123@google.com"));
    assert_eq!(reqs[2].method, Method::Post);
    assert!(rig.http.url(2).ends_with("/events/import"));

    // Found -> PATCH with attendeesOmitted, Updated.
    rig.http.push(200, &json!({"items": [{"id": "g1"}]}));
    rig.http.push(200, &g2);
    let reply = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Tentative,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("tentative respond");
    assert_eq!(reply.calendar_action, CalendarInvitationActionV1::Updated);
    let patch_idx = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[patch_idx].method, Method::Patch);
    assert_eq!(rig.http.body(patch_idx)["attendeesOmitted"], true);

    // Instance-only without a stored series -> Unsupported.
    let inv_inst = crate::invite::parse(GOOGLE_INVITE_INSTANCE.as_bytes()).expect("parse inst");
    rig.http.push(200, &json!({"items": []}));
    let err = rig
        .service
        .respond_invitation(
            &inv_inst,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .unwrap_err();
    assert_eq!(err, CalendarError::Unsupported);
}

#[tokio::test]
async fn accepting_into_the_organizers_own_google_calendar_leaves_the_answer_to_the_reply() {
    use crate::invite::{DeclineMode, Response};
    use crate::service::CalendarInvitationActionV1;

    // T-748: the account organized the event, from this calendar or from
    // another calendar of the same account. Google refuses a patch or an
    // import there; the reply mail carries the answer.
    let rig = rig();
    rig.http.push(
        200,
        &json!({"items": [
            {"id": "ann@example.com", "summary": "Ann", "accessRole": "owner", "primary": true},
            {"id": "team@group.calendar.google.com", "summary": "Team", "accessRole": "owner"}
        ]}),
    );
    rig.service
        .add_oauth_account(&grant(Provider::Google, vec![Purpose::Calendar]), None)
        .await
        .expect("account");
    let calendars = rig.service.calendars();
    let primary = calendars
        .iter()
        .find(|c| c.name == "Ann")
        .expect("primary")
        .id
        .clone();
    let inv = crate::invite::parse(GOOGLE_INVITE_REQUEST.as_bytes()).expect("parse");
    let own = vec!["ann@example.com".to_owned()];
    let organizer_copy = json!({"items": [
        {"id": "g1", "organizer": {"email": "dana@gmail.example", "self": true}}
    ]});

    // The chosen calendar holds the organizer's copy: one lookup, no patch.
    rig.http.push(200, &organizer_copy);
    let before = rig.http.requests().len();
    let reply = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&primary),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("accept own event");
    assert_eq!(reply.calendar_action, CalendarInvitationActionV1::None);
    assert!(reply.ics.contains("METHOD:REPLY"));
    let requests = rig.http.requests();
    assert_eq!(requests.len(), before + 1);
    assert_eq!(requests[before].method, Method::Get);

    // Not in the chosen calendar, but another calendar of the account
    // organizes it: two lookups, no import.
    rig.http.push(200, &json!({"items": []}));
    rig.http.push(200, &organizer_copy);
    let before = rig.http.requests().len();
    let reply = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&primary),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("accept event of another calendar");
    assert_eq!(reply.calendar_action, CalendarInvitationActionV1::None);
    let requests = rig.http.requests();
    assert_eq!(requests.len(), before + 2);
    assert!(requests[before..].iter().all(|r| r.method == Method::Get));
    assert!(rig
        .http
        .url(before + 1)
        .contains("team%40group.calendar.google.com"));
}

#[tokio::test]
async fn a_google_invited_copy_is_answered_as_its_own_attendee_and_a_refusal_is_invalid_input() {
    use crate::invite::{DeclineMode, Response};

    let rig = google_rig().await;
    let cal_id = rig
        .service
        .calendars()
        .into_iter()
        .find(|c| !c.read_only)
        .expect("writable cal")
        .id;
    let inv = crate::invite::parse(GOOGLE_INVITE_REQUEST.as_bytes()).expect("parse");
    let own = vec!["ann@example.com".to_owned()];

    // Google lists the person under another address of theirs: that one answers.
    rig.http.push(
        200,
        &json!({"items": [{"id": "g1",
            "organizer": {"email": "dana@gmail.example"},
            "attendees": [{"email": "ann.alias@example.com", "self": true}]}]}),
    );
    rig.http.push(
        200,
        &json!({"id": "g1", "summary": "Sync",
            "start": {"dateTime": "2026-01-21T09:00:00Z"},
            "end": {"dateTime": "2026-01-21T09:30:00Z"}}),
    );
    rig.service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("accept");
    let patch = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[patch].method, Method::Patch);
    assert_eq!(
        rig.http.body(patch)["attendees"][0]["email"],
        "ann.alias@example.com"
    );

    // Google refuses the import with 400: the person reads that the request
    // was refused, not that the server broke.
    rig.http.push(200, &json!({"items": []}));
    rig.http.push(
        400,
        &json!({"error": {"code": 400, "errors": [{"reason": "invalid"}]}}),
    );
    let error = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .unwrap_err();
    assert_eq!(error, CalendarError::InvalidInput);
}

#[tokio::test]
async fn accepting_an_invitation_into_microsoft_answers_the_stored_copy_or_creates_one() {
    use crate::invite::{DeclineMode, Response};
    use crate::service::CalendarInvitationActionV1;

    let rig = graph_rig().await;
    let cal_id = rig
        .service
        .calendars()
        .into_iter()
        .find(|c| !c.read_only)
        .expect("writable cal")
        .id;
    let inv = crate::invite::parse(GOOGLE_INVITE_REQUEST.as_bytes()).expect("parse");
    let own = vec!["ann@example.com".to_owned()];

    // Found -> POST .../accept with sendResponse false then a first full read, Updated.
    rig.http.push(200, &json!({"value": [{"id": "AAMk1"}]}));
    rig.http.push(202, &Value::Null);
    rig.http.push(
        200,
        &json!({"value": [], "@odata.deltaLink": delta_link("D1")}),
    );
    let reply = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("graph accept");
    assert_eq!(reply.calendar_action, CalendarInvitationActionV1::Updated);
    let reqs = rig.http.requests();
    let accept_idx = reqs.len() - 3;
    assert_eq!(reqs[accept_idx].method, Method::Post);
    assert!(rig.http.url(accept_idx).ends_with("/AAMk1/accept"));
    assert_eq!(rig.http.body(accept_idx), json!({"sendResponse": false}));
    let delta_idx = reqs.len() - 2;
    assert_eq!(reqs[delta_idx].method, Method::Get);
    assert!(rig.http.url(delta_idx).contains("/calendarView/delta"));

    // Not found -> POST {calendar}/events whose body has no attendees, Created.
    rig.http.push(200, &json!({"value": []}));
    rig.http.push(
        200,
        &json!({
            "id": "m2",
            "subject": "Sync",
            "start": {"dateTime": "2026-01-21T09:00:00", "timeZone": "UTC"},
            "end": {"dateTime": "2026-01-21T09:30:00", "timeZone": "UTC"}
        }),
    );
    let reply = rig
        .service
        .respond_invitation(
            &inv,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .expect("graph create");
    assert_eq!(reply.calendar_action, CalendarInvitationActionV1::Created);
    let create_idx = rig.http.requests().len() - 1;
    assert_eq!(rig.http.requests()[create_idx].method, Method::Post);
    assert_eq!(rig.http.url(create_idx), format!("{GRAPH_CAL}/events"));
    assert!(rig.http.body(create_idx).get("attendees").is_none());

    // Instance-only -> Unsupported with no request.
    let inv_inst = crate::invite::parse(GOOGLE_INVITE_INSTANCE.as_bytes()).expect("parse inst");
    let before = rig.http.requests().len();
    let err = rig
        .service
        .respond_invitation(
            &inv_inst,
            &own,
            Response::Accept,
            Some(&cal_id),
            DeclineMode::KeepDeclined,
        )
        .await
        .unwrap_err();
    assert_eq!(err, CalendarError::Unsupported);
    assert_eq!(rig.http.requests().len(), before);
}

#[test]
fn away_and_focus_events_map_to_google_types_and_microsoft_show_as() {
    use crate::model::EventKind;
    let typed = |kind: &str| {
        let Some(Item::Event { event, .. }) = google::parse_event(&json!({
            "id": "t", "eventType": kind,
            "start": {"dateTime": "2026-01-13T09:00:00Z"},
            "end": {"dateTime": "2026-01-13T10:00:00Z"}}))
        else {
            panic!("event");
        };
        event
    };
    assert_eq!(typed("outOfOffice").kind, EventKind::OutOfOffice);
    assert_eq!(typed("focusTime").kind, EventKind::FocusTime);
    assert_eq!(typed("workingLocation").kind, EventKind::Default);

    // Only a new Google event carries its type; a patch never does.
    let mut away = typed("default");
    let mut body = google::event_body(&away, true);
    google::kind_fields(&mut body, away.kind);
    assert!(body.get("eventType").is_none());
    away.kind = EventKind::OutOfOffice;
    google::kind_fields(&mut body, away.kind);
    assert_eq!(body["eventType"], "outOfOffice");
    assert_eq!(
        body["outOfOfficeProperties"],
        json!({"autoDeclineMode": "declineNone"})
    );
    let mut focus = google::event_body(&away, true);
    google::kind_fields(&mut focus, EventKind::FocusTime);
    assert_eq!(focus["eventType"], "focusTime");
    assert!(focus.get("focusTimeProperties").is_some());

    let mut oof = graph_event("o", "Leave", "2026-01-13T09:00:00", "2026-01-13T17:00:00");
    oof["showAs"] = json!("oof");
    let Some(Item::Event { event, .. }) = graph::parse_event(&oof) else {
        panic!("event");
    };
    assert_eq!(event.kind, EventKind::OutOfOffice);
    assert_eq!(
        graph::event_body(&event, false).expect("body")["showAs"],
        "oof"
    );
    let mut plain = event.clone();
    plain.kind = EventKind::Default;
    assert!(graph::event_body(&plain, false)
        .expect("body")
        .get("showAs")
        .is_none());
    plain.kind = EventKind::FocusTime;
    assert_eq!(
        graph::event_body(&plain, false).err(),
        Some(CalendarError::Unsupported)
    );
}

#[tokio::test]
async fn a_google_away_event_is_created_with_its_type_and_the_type_stays() {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http.push(200, &json!({"items": []}));
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();

    rig.http.push(
        200,
        &json!({"id": "away1", "etag": "\"a1\"", "summary": "Leave",
                "eventType": "outOfOffice",
                "start": berlin("2026-01-13T10:00:00+01:00"),
                "end": berlin("2026-01-13T11:00:00+01:00")}),
    );
    let mut away = draft("Leave", None);
    away.kind = Some("out_of_office".to_owned());
    rig.service
        .create_event(&calendar, &away)
        .await
        .expect("create");
    let at = rig.http.requests().len() - 1;
    assert_eq!(rig.http.body(at)["eventType"], "outOfOffice");

    // Google keeps the type: changing it is refused before any request.
    let sent = rig.http.requests().len();
    let mut focus = draft("Leave", None);
    focus.kind = Some("focus_time".to_owned());
    assert_eq!(
        rig.service
            .update_event(&calendar, "away1", &focus)
            .await
            .unwrap_err(),
        CalendarError::Unsupported
    );
    assert_eq!(rig.http.requests().len(), sent);
}

#[tokio::test]
async fn google_and_microsoft_send_the_guest_list() {
    let rig = google_rig().await;
    let (page1, page2) = google_first_sync();
    rig.http.push(200, &page1);
    rig.http.push(200, &page2);
    rig.http.push(200, &json!({"items": []}));
    rig.service.sync_all().await;
    let calendar = rig.service.calendars()[0].id.clone();
    rig.http.push(
        200,
        &json!({"id": "meet1", "etag": "\"m1\"", "summary": "Sync",
                "attendees": [{"email": "bob@example.com", "responseStatus": "needsAction"}],
                "start": berlin("2026-01-13T10:00:00+01:00"),
                "end": berlin("2026-01-13T11:00:00+01:00")}),
    );
    let mut meeting = draft("Sync", None);
    meeting.attendees = Some(vec!["Bob@example.com".to_owned()]);
    rig.service
        .create_event(&calendar, &meeting)
        .await
        .expect("create");
    let at = rig.http.requests().len() - 1;
    assert!(rig.http.url(at).contains("sendUpdates=all"));
    assert_eq!(
        rig.http.body(at)["attendees"][0]["email"],
        "bob@example.com"
    );

    // Microsoft: the guests go in the body; the server sends the invitations.
    let Some(Item::Event { mut event, .. }) = graph::parse_event(&graph_event(
        "g1",
        "Sync",
        "2026-01-13T09:00:00",
        "2026-01-13T10:00:00",
    )) else {
        panic!("event");
    };
    assert!(graph::event_body(&event, false)
        .expect("body")
        .get("attendees")
        .is_none());
    event.attendees = vec![crate::model::Person {
        email: "bob@example.com".to_owned(),
        name: Some("Bob".to_owned()),
        partstat: crate::model::PartStat::NeedsAction,
    }];
    let body = graph::event_body(&event, false).expect("body");
    assert_eq!(
        body["attendees"],
        json!([{"emailAddress": {"address": "bob@example.com", "name": "Bob"}, "type": "required"}])
    );
}

#[tokio::test]
async fn google_insufficient_permissions_403_marks_sign_in_failed() {
    let rig = google_rig().await;
    let account_id = rig.service.accounts()[0].id.clone();
    let calendar_id = rig.service.calendars()[0].id.clone();
    let insufficient = json!({
        "error": {
            "code": 403,
            "errors": [{"reason": "insufficientPermissions"}]
        }
    });
    let other_forbidden = json!({
        "error": {
            "code": 403,
            "errors": [{"reason": "forbiddenForNonOrganizer"}]
        }
    });

    // A 403 with another reason stays Forbidden and does not mark sign_in_failed.
    rig.http.push(403, &other_forbidden);
    let err = rig
        .service
        .create_event(&calendar_id, &draft("Blocked", None))
        .await
        .unwrap_err();
    assert_eq!(err, CalendarError::Forbidden);
    assert!(rig.service.sign_in_failed().is_empty());

    rig.http.push(403, &other_forbidden);
    rig.http.push(403, &other_forbidden);
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Forbidden));
    assert!(rig.service.sign_in_failed().is_empty());

    // A write answered with 403 insufficientPermissions returns Unauthorized and marks sign_in_failed.
    rig.http.push(403, &insufficient);
    let err = rig
        .service
        .create_event(&calendar_id, &draft("No scope", None))
        .await
        .unwrap_err();
    assert_eq!(err, CalendarError::Unauthorized);
    assert_eq!(rig.service.sign_in_failed(), vec![account_id.clone()]);

    // A successful sync takes the account off sign_in_failed again.
    rig.http
        .push(200, &json!({"items": [], "nextSyncToken": "S1"}));
    rig.http.push(200, &json!({"items": []}));
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    assert!(rig.service.sign_in_failed().is_empty());

    // A sync answered with 403 insufficientPermissions returns Unauthorized and marks sign_in_failed.
    rig.http.push(403, &insufficient);
    rig.http.push(403, &insufficient);
    let report = rig.service.sync_all().await;
    assert_eq!(report.outcomes[0].error, Some(CalendarError::Unauthorized));
    assert_eq!(rig.service.sign_in_failed(), vec![account_id]);

    // A subsequent successful sync clears it again.
    rig.http
        .push(200, &json!({"items": [], "nextSyncToken": "S2"}));
    rig.http.push(200, &json!({"items": []}));
    let report = rig.service.sync_all().await;
    assert!(
        report.outcomes.iter().all(|o| o.error.is_none()),
        "{report:?}"
    );
    assert!(rig.service.sign_in_failed().is_empty());
}
