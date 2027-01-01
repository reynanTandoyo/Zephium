//! Tools for events with guests (`docs/fork-ai-tools.md`, T-1369,
//! T-1370): `calendar_invite`, `calendar_change_meeting` and
//! `calendar_cancel_meeting`. They write through the same service calls as the
//! window, so the account's server tells the guests. Only events the person
//! organises are changed or cancelled.

use std::sync::Arc;

use serde_json::{json, Map, Value};
use zephium_calendar::api::{CalendarAccountKindV1, CalendarEventDraftV1, CalendarV1};
use zephium_calendar::jiff::tz::TimeZone;
use zephium_calendar::model::Event;
use zephium_calendar::service::CalendarService;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::calendar_series::{first_dates, repeat_schema, repeat_words};
use super::calendar_write::{
    change_names, create_draft, dates_text, invitation_when, parse_changes, parse_create,
    target_draft, target_of, when_text, write_failed, CalendarWriteTools, CreateArgs, Scope,
    Target, UpdateArgs, MAX_UID,
};
use super::common::{feature_gate, one_line, private_now, spec};
use super::mail_send::address_list;

const INVITE: &str = "calendar_invite";
const CHANGE: &str = "calendar_change_meeting";
const CANCEL: &str = "calendar_cancel_meeting";
/// Longest note of a cancellation, in characters.
const MAX_NOTE: usize = 1000;
/// Cancelling is for the organizer; others answer the invitation.
const NOT_ORGANIZER: &str =
    "uid: the person does not organise this meeting, so answer it with calendar_respond";
/// Most guests of a meeting; the card lists every one.
const MAX_GUESTS: usize = 20;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "calendar_invite",
        action: "create",
        inner: "calendar_invite",
        outside: true,
    },
    Row {
        group: "calendar_invite",
        action: "change",
        inner: "calendar_change_meeting",
        outside: true,
    },
    Row {
        group: "calendar_invite",
        action: "cancel",
        inner: "calendar_cancel_meeting",
        outside: true,
    },
];

pub(crate) struct CalendarGuestsTools {
    app: tauri::AppHandle,
}

impl CalendarGuestsTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

// -- pure parts --------------------------------------------------------------

/// The guests of a call, each checked as a recipient of `mail_send` and listed
/// once, in lower case. `None` when the argument is absent and not required.
fn guests_arg(args: &Value, required: bool) -> Result<Option<Vec<String>>, ToolRefusal> {
    if !required && matches!(args.get("guests"), None | Some(Value::Null)) {
        return Ok(None);
    }
    let mut guests: Vec<String> = Vec::new();
    for address in address_list(args, "guests", true)? {
        let address = address.to_lowercase();
        if !guests.contains(&address) {
            guests.push(address);
        }
    }
    Ok(Some(guests))
}

#[derive(Debug)]
struct InviteArgs {
    event: CreateArgs,
    guests: Vec<String>,
    online: bool,
}

fn parse_invite(args: &Value, zone: &TimeZone) -> Result<InviteArgs, ToolRefusal> {
    let Some(object) = args.as_object() else {
        return Err(ToolRefusal::Invalid);
    };
    let online = match args.get("online") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(online)) => *online,
        Some(_) => return Err(ToolRefusal::Argument("online")),
    };
    let guests = guests_arg(args, true)?.ok_or(ToolRefusal::Argument("guests"))?;
    // The rest is the event of `calendar_create`, which refuses unknown keys.
    let mut event: Map<String, Value> = object.clone();
    event.remove("guests");
    event.remove("online");
    Ok(InviteArgs {
        event: parse_create(&Value::Object(event), zone)?,
        guests,
        online,
    })
}

#[derive(Debug)]
struct ChangeArgs {
    update: UpdateArgs,
    guests: Option<Vec<String>>,
}

fn parse_change(args: &Value) -> Result<ChangeArgs, ToolRefusal> {
    let Some(object) = args.as_object() else {
        return Err(ToolRefusal::Invalid);
    };
    if !only_keys(
        args,
        &[
            "uid", "calendar", "title", "start", "end", "location", "notes", "guests", "scope",
            "date",
        ],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let guests = guests_arg(args, false)?;
    let mut rest = object.clone();
    rest.remove("guests");
    let update = parse_changes(&Value::Object(rest))?;
    if guests.is_none() && change_names(&update).is_empty() {
        return Err(ToolRefusal::Invalid);
    }
    // Guests belong to the whole series.
    if guests.is_some() && update.asked.scope == Some(Scope::One) {
        return Err(ToolRefusal::Argument("guests"));
    }
    Ok(ChangeArgs { update, guests })
}

/// The note goes into `update.notes`, alone until the plan adds the old notes.
fn parse_cancel(args: &Value) -> Result<ChangeArgs, ToolRefusal> {
    let Some(object) = args.as_object() else {
        return Err(ToolRefusal::Invalid);
    };
    if !only_keys(args, &["uid", "calendar", "note", "scope", "date"]) {
        return Err(ToolRefusal::Invalid);
    }
    let note = match args.get("note") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .map(str::trim)
                .filter(|note| {
                    !note.is_empty()
                        && note.chars().count() <= MAX_NOTE
                        && !note
                            .chars()
                            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
                })
                .ok_or(ToolRefusal::Argument("note"))?
                .to_owned(),
        ),
    };
    let mut rest = object.clone();
    rest.remove("note");
    let mut update = parse_changes(&Value::Object(rest))?;
    update.notes = note;
    Ok(ChangeArgs {
        update,
        guests: None,
    })
}

/// Validates the arguments against `zone`; no gate, no service.
pub(super) fn check(tool: &str, args: &Value, zone: &TimeZone) -> Result<(), ToolRefusal> {
    match tool {
        INVITE => parse_invite(args, zone).map(|_| ()),
        CHANGE => parse_change(args).map(|_| ()),
        CANCEL => parse_cancel(args).map(|_| ()),
        _ => Err(ToolRefusal::Invalid),
    }
}

fn invite_draft(invite: &InviteArgs, zone_name: Option<&str>) -> CalendarEventDraftV1 {
    let mut draft = create_draft(&invite.event, zone_name);
    draft.attendees = Some(invite.guests.clone());
    draft.online_meeting = invite.online.then_some(true);
    draft
}

/// The rule of the event editor: guests are the organizer's to change, so an
/// event is changed only without an organizer or with `own` as its organizer.
fn organised_by(parts: &[Event], own: &str) -> bool {
    parts
        .iter()
        .flat_map(|part| std::iter::once(part).chain(part.overrides.iter()))
        .filter_map(|event| event.organizer.as_ref())
        .all(|organizer| !own.is_empty() && organizer.email.eq_ignore_ascii_case(own))
}

/// The guests stored on any part, each once, without the organizer.
fn stored_guests(parts: &[Event], own: &str) -> Vec<String> {
    let mut guests: Vec<String> = Vec::new();
    for person in parts
        .iter()
        .flat_map(|part| std::iter::once(part).chain(part.overrides.iter()))
        .flat_map(|event| event.attendees.iter())
    {
        let address = person.email.to_lowercase();
        if !address.eq_ignore_ascii_case(own) && !guests.contains(&address) {
            guests.push(address);
        }
    }
    guests
}

/// A change of a meeting, ready to show and to write.
struct Plan {
    target: Target,
    draft: CalendarEventDraftV1,
    /// The guests after the change.
    guests: Vec<String>,
    removed: Vec<String>,
}

fn plan_change(
    mut parts: Vec<Event>,
    change: &ChangeArgs,
    own: &str,
    zone: &TimeZone,
) -> Result<Plan, ToolRefusal> {
    if parts.is_empty() {
        return Err(ToolRefusal::NotFound);
    }
    if !organised_by(&parts, own) {
        return Err(ToolRefusal::Invalid);
    }
    let before = stored_guests(&parts, own);
    let guests = change.guests.clone().unwrap_or_else(|| before.clone());
    // An event without guests is `calendar_update`'s; a card never cuts a list.
    if guests.is_empty() || guests.len() > MAX_GUESTS {
        return Err(ToolRefusal::Invalid);
    }
    let removed = before
        .into_iter()
        .filter(|address| !guests.contains(address))
        .collect();
    // The draft carries no guests, so the service keeps the stored ones; the
    // copies without them pass the checks of an event without guests.
    for part in &mut parts {
        part.attendees.clear();
        for item in &mut part.overrides {
            item.attendees.clear();
        }
    }
    let update = &change.update;
    let moves = update.start.is_some() || update.end.is_some();
    let target = target_of(parts, update.asked, moves, zone)?;
    if change.guests.is_some() && matches!(target, Target::One { .. }) {
        return Err(ToolRefusal::Argument("guests"));
    }
    let mut draft = target_draft(&target, update, zone)?;
    draft.attendees.clone_from(&change.guests);
    Ok(Plan {
        target,
        draft,
        guests,
        removed,
    })
}

/// A cancellation of a meeting; with a note, `draft` has it above the old notes.
fn plan_cancel(
    parts: Vec<Event>,
    mut cancel: ChangeArgs,
    own: &str,
    zone: &TimeZone,
) -> Result<Plan, ToolRefusal> {
    if parts.is_empty() {
        return Err(ToolRefusal::NotFound);
    }
    if !organised_by(&parts, own) {
        return Err(ToolRefusal::Argument(NOT_ORGANIZER));
    }
    let note = cancel.update.notes.take();
    let mut plan = plan_change(parts, &cancel, own, zone)?;
    if let Some(note) = note {
        plan.draft.description = if plan.draft.description.is_empty() {
            note
        } else {
            format!("{note}\n\n{}", plan.draft.description)
        };
    }
    Ok(plan)
}

/// What the guests receive, for the card.
fn gets_text(noted: bool) -> &'static str {
    if noted {
        "Your note as an update, then the cancellation"
    } else {
        "The cancellation"
    }
}

/// Who sends the invitation for a calendar of this kind of account.
fn sends_text(kind: CalendarAccountKindV1) -> &'static str {
    match kind {
        CalendarAccountKindV1::Google => "Yes, Google sends it to the guests",
        CalendarAccountKindV1::Microsoft => "Yes, Microsoft sends it to the guests",
        _ => "Yes, if the calendar server sends invitations",
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let day_or_time = json!({"type": "string", "maxLength": 16, "description": "YYYY-MM-DDTHH:MM, or YYYY-MM-DD for all day"});
    let guests = json!({
        "type": "array",
        "items": {"type": "string", "maxLength": 254},
        "maxItems": MAX_GUESTS
    });
    let date = json!({"type": "string", "maxLength": 10, "description": "YYYY-MM-DD"});
    let title = json!({"type": "string", "maxLength": 200});
    let location = json!({"type": "string", "maxLength": 200});
    let notes = json!({"type": "string", "maxLength": 2000});
    let calendar = json!({"type": "string", "maxLength": 64});
    vec![
        spec(
            INVITE,
            "Create a meeting and invite guests. Give start and end as times, or as YYYY-MM-DD days for all day (end day included); date for one day. online adds a video call (Google, Microsoft).",
            json!({
                "title": title.clone(),
                "start": day_or_time.clone(),
                "end": day_or_time.clone(),
                "date": date.clone(),
                "guests": guests.clone(),
                "online": {"type": "boolean"},
                "calendar": calendar.clone(),
                "location": location.clone(),
                "notes": notes.clone(),
                "reminder_minutes": {"type": "integer", "maximum": 60},
                "repeat": repeat_schema()
            }),
            &["title", "guests"],
            Source::Calendar,
            Risk::Outward,
        ),
        spec(
            CHANGE,
            "Change a meeting the person organises; guests are told. Give start and end as times, or as YYYY-MM-DD days for an all-day meeting (end day included). guests replaces the list. A repeating one needs scope, and date for one or for new times.",
            json!({
                "uid": {"type": "string", "maxLength": MAX_UID},
                "calendar": calendar,
                "title": title,
                "start": day_or_time.clone(),
                "end": day_or_time,
                "location": location,
                "notes": notes,
                "guests": guests,
                "scope": {"type": "string", "enum": ["one", "all"]},
                "date": date
            }),
            &["uid", "calendar"],
            Source::Calendar,
            Risk::Outward,
        ),
        spec(
            CANCEL,
            "Cancel a meeting the person organises. note is sent to the guests first. A repeating one needs scope, and date for one.",
            json!({
                "uid": {"type": "string", "maxLength": MAX_UID},
                "calendar": {"type": "string", "maxLength": 64},
                "note": {"type": "string", "maxLength": MAX_NOTE},
                "scope": {"type": "string", "enum": ["one", "all"]},
                "date": {"type": "string", "maxLength": 10, "description": "YYYY-MM-DD"}
            }),
            &["uid", "calendar"],
            Source::Calendar,
            Risk::Outward,
        ),
    ]
}

// -- the calendar module -----------------------------------------------------

/// The kind and the signed-in address of the account of `calendar`.
fn account_of(
    service: &CalendarService,
    calendar: &CalendarV1,
) -> Result<(CalendarAccountKindV1, String), ToolRefusal> {
    service
        .accounts()
        .into_iter()
        .find(|account| account.id == calendar.account_id)
        .map(|account| (account.kind, account.username.unwrap_or_default()))
        .ok_or(ToolRefusal::NotFound)
}

/// A new meeting with its calendar and the kind of its account.
fn planned_invite(
    service: &CalendarService,
    args: &Value,
    zone: &TimeZone,
) -> Result<(InviteArgs, CalendarV1, CalendarAccountKindV1), ToolRefusal> {
    let invite = parse_invite(args, zone)?;
    let calendar = CalendarWriteTools::calendar_for(service, invite.event.calendar.as_deref())?;
    let (kind, _) = account_of(service, &calendar)?;
    // Only Google and Microsoft can make a call.
    if invite.online
        && !matches!(
            kind,
            CalendarAccountKindV1::Google | CalendarAccountKindV1::Microsoft
        )
    {
        return Err(ToolRefusal::Argument("online"));
    }
    Ok((invite, calendar, kind))
}

fn planned_change(
    service: &CalendarService,
    args: &Value,
    zone: &TimeZone,
) -> Result<(ChangeArgs, CalendarV1, CalendarAccountKindV1, Plan), ToolRefusal> {
    let change = parse_change(args)?;
    let calendar = CalendarWriteTools::calendar_for(service, Some(&change.update.calendar))?;
    let (kind, own) = account_of(service, &calendar)?;
    let parts = CalendarWriteTools::parts(service, &calendar.id, &change.update.uid);
    let plan = plan_change(parts, &change, &own, zone)?;
    Ok((change, calendar, kind, plan))
}

fn planned_cancel(
    service: &CalendarService,
    args: &Value,
    zone: &TimeZone,
) -> Result<(ChangeArgs, CalendarV1, Plan), ToolRefusal> {
    let cancel = parse_cancel(args)?;
    let calendar = CalendarWriteTools::calendar_for(service, Some(&cancel.update.calendar))?;
    let (_, own) = account_of(service, &calendar)?;
    let parts = CalendarWriteTools::parts(service, &calendar.id, &cancel.update.uid);
    let plan = plan_cancel(parts, parse_cancel(args)?, &own, zone)?;
    Ok((cancel, calendar, plan))
}

impl CalendarGuestsTools {
    /// Sends the note as an update of the meeting, when there is one, then
    /// deletes as the window does. A failed note deletes nothing.
    async fn cancel(
        &self,
        service: &CalendarService,
        args: &Value,
        zone: &TimeZone,
    ) -> Result<&'static str, ToolRefusal> {
        let (cancel, calendar, plan) = planned_cancel(service, args, zone)?;
        let uid = &cancel.update.uid;
        let noted = cancel.update.notes.is_some();
        if noted {
            let sent = match &plan.target {
                Target::One { recurrence_id, .. } => {
                    service
                        .update_occurrence(&calendar.id, uid, recurrence_id, &plan.draft)
                        .await
                }
                _ => service.update_event(&calendar.id, uid, &plan.draft).await,
            };
            if let Err(error) = sent {
                write_failed(service, "cancel_note", &calendar, error);
                return Ok("The note could not be added, so nothing was deleted. The meeting still stands.");
            }
        }
        let deleted = match &plan.target {
            Target::One { recurrence_id, .. } => {
                service
                    .delete_occurrence(&calendar.id, uid, recurrence_id)
                    .await
            }
            _ => service.delete_event(&calendar.id, uid).await,
        };
        match deleted {
            Ok(()) => Ok("Meeting cancelled."),
            Err(error) => {
                let refusal = write_failed(service, "cancel_meeting", &calendar, error);
                if noted {
                    Ok("The note was sent to the guests, but the meeting could not be deleted and still stands.")
                } else {
                    Err(refusal)
                }
            }
        }
    }

    fn gate(&self) -> Result<(), ToolRefusal> {
        private_now()?;
        feature_gate(crate::calendar::ask_enabled())
    }

    fn service(&self) -> Result<Arc<CalendarService>, ToolRefusal> {
        crate::calendar::ask_service(&self.app).map_err(|_| ToolRefusal::Unavailable)
    }

    fn preview_of(
        &self,
        tool: &str,
        args: &Value,
        zone: &TimeZone,
    ) -> Result<ToolPreview, ToolRefusal> {
        let service = self.service()?;
        let mut preview = ToolPreview {
            items: 1,
            ..ToolPreview::default()
        };
        let mut row = |name: &str, value: String| {
            preview.rows.push((name.to_owned(), value));
        };
        let label = match tool {
            INVITE => {
                let (invite, calendar, kind) = planned_invite(&service, args, zone)?;
                row("Title", invite.event.title.clone());
                row("When", when_text(&invite.event.when));
                row("Guests", invite.guests.join(", "));
                row("Invitation", sends_text(kind).to_owned());
                row("Calendar", one_line(&calendar.name, 100));
                if invite.online {
                    row("Video call", "Added".to_owned());
                }
                if let Some(rule) = &invite.event.repeat {
                    row("Repeats", repeat_words(rule));
                    row(
                        "First dates",
                        first_dates(&invite_draft(&invite, zone.iana_name()))?,
                    );
                }
                "Invite guests to a meeting"
            }
            CHANGE => {
                let (change, calendar, kind, plan) = planned_change(&service, args, zone)?;
                let summary = match &plan.target {
                    Target::Single(event) | Target::One { event, .. } => &event.summary,
                    Target::All { master, .. } => &master.summary,
                };
                row("Title", one_line(summary, 100));
                let mut when = invitation_when(&plan.draft.start, &plan.draft.end, zone);
                if let Some(tzid) = &plan.draft.tzid {
                    when = format!("{when} ({tzid})");
                }
                row("When", one_line(&when, 100));
                row(
                    "Guests",
                    one_line(&plan.guests.join(", "), MAX_GUESTS * 256),
                );
                if !plan.removed.is_empty() {
                    row("Removed", one_line(&plan.removed.join(", "), 100 * 256));
                }
                row("Invitation", sends_text(kind).to_owned());
                row("Calendar", one_line(&calendar.name, 100));
                let mut names = change_names(&change.update);
                if change.guests.is_some() {
                    if !names.is_empty() {
                        names.push_str(", ");
                    }
                    names.push_str("guests");
                }
                row("Changes", names);
                if let Some(dates) = dates_text(&plan.target) {
                    row("Dates", dates);
                }
                let moves = change.update.start.is_some() || change.update.end.is_some();
                if let Target::All { master, .. } = &plan.target {
                    if moves && !(master.exdates.is_empty() && master.overrides.is_empty()) {
                        row(
                            "Also",
                            "Earlier changes to single dates are dropped".to_owned(),
                        );
                    }
                }
                "Change a meeting with guests"
            }
            CANCEL => {
                let (cancel, calendar, plan) = planned_cancel(&service, args, zone)?;
                let summary = match &plan.target {
                    Target::Single(event) | Target::One { event, .. } => &event.summary,
                    Target::All { master, .. } => &master.summary,
                };
                row("Title", one_line(summary, 100));
                let when = invitation_when(&plan.draft.start, &plan.draft.end, zone);
                row("When", one_line(&when, 100));
                row(
                    "Dates",
                    dates_text(&plan.target).unwrap_or_else(|| "1 date".to_owned()),
                );
                row(
                    "Guests",
                    one_line(&plan.guests.join(", "), MAX_GUESTS * 256),
                );
                row(
                    "Guests get",
                    gets_text(cancel.update.notes.is_some()).to_owned(),
                );
                if let Some(note) = &cancel.update.notes {
                    row("Note", one_line(note, MAX_NOTE * 4));
                }
                row("Calendar", one_line(&calendar.name, 100));
                "Cancel a meeting"
            }
            _ => return Err(ToolRefusal::Invalid),
        };
        preview.label = label.to_owned();
        Ok(preview)
    }
}

impl AppTools for CalendarGuestsTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            let zone = zephium_calendar::tz::viewer_zone();
            check(&request.name, &request.args, &zone)?;
            self.preview_of(&request.name, &request.args, &zone)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            self.gate()?;
            let zone = zephium_calendar::tz::viewer_zone();
            check(&request.name, &request.args, &zone)?;
            let service = self.service()?;
            let content = match request.name.as_str() {
                INVITE => {
                    let (invite, calendar, _) = planned_invite(&service, &request.args, &zone)?;
                    let draft = invite_draft(&invite, zone.iana_name());
                    service
                        .create_event(&calendar.id, &draft)
                        .await
                        .map_err(|error| write_failed(&service, "invite", &calendar, error))?;
                    "Meeting created and guests invited."
                }
                CHANGE => {
                    let (change, calendar, _, plan) =
                        planned_change(&service, &request.args, &zone)?;
                    let uid = &change.update.uid;
                    match &plan.target {
                        Target::One { recurrence_id, .. } => {
                            service
                                .update_occurrence(&calendar.id, uid, recurrence_id, &plan.draft)
                                .await
                        }
                        _ => service.update_event(&calendar.id, uid, &plan.draft).await,
                    }
                    .map_err(|error| write_failed(&service, "change_meeting", &calendar, error))?;
                    "Meeting changed."
                }
                CANCEL => self.cancel(&service, &request.args, &zone).await?,
                _ => return Err(ToolRefusal::Invalid),
            };
            crate::calendar::ask_changed(&self.app);
            Ok(ToolOutput {
                content: content.to_owned(),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_calendar::model::{EventStatus, EventTime, PartStat, Person, TimeKind};

    const OWN: &str = "me@example.com";

    fn invite(extra: Value) -> Value {
        let mut args = json!({
            "title": "Review",
            "start": "2026-12-08T09:00",
            "end": "2026-12-08T10:00",
            "guests": ["Ann@example.com", "ann@example.com"]
        });
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            args[key] = value;
        }
        args
    }

    fn change(extra: Value) -> Value {
        let mut args = json!({"uid": "uid-1", "calendar": "c1"});
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            args[key] = value;
        }
        args
    }

    fn person(email: &str) -> Person {
        Person {
            email: email.to_owned(),
            name: None,
            partstat: PartStat::NeedsAction,
        }
    }

    fn meeting(organizer: &str) -> Event {
        let at = |text: &str| EventTime {
            kind: TimeKind::Utc,
            local: text.parse().unwrap(),
        };
        Event {
            uid: "uid-1".to_owned(),
            summary: "Review".to_owned(),
            description: String::new(),
            location: String::new(),
            start: at("2026-12-08T09:00:00"),
            end: at("2026-12-08T10:00:00"),
            status: EventStatus::Confirmed,
            kind: Default::default(),
            organizer: Some(person(organizer)),
            attendees: vec![person(OWN), person("ann@example.com")],
            alarms: Vec::new(),
            url: None,
            sequence: 0,
            rrule: None,
            rdates: Vec::new(),
            exdates: Vec::new(),
            recurrence_id: None,
            overrides: Vec::new(),
        }
    }

    #[test]
    fn an_invitation_checks_every_guest_and_refuses_unknown_keys() {
        let parsed = parse_invite(&invite(json!({"online": true})), &TimeZone::UTC).unwrap();
        assert_eq!(parsed.guests, ["ann@example.com"]);
        let draft = invite_draft(&parsed, Some("UTC"));
        assert_eq!(draft.attendees, Some(parsed.guests.clone()));
        assert_eq!(draft.online_meeting, Some(true));
        let many: Vec<String> = (0..21).map(|n| format!("g{n}@example.com")).collect();
        for bad in [
            json!({"guests": null}),
            json!({"guests": []}),
            json!({"guests": ["ann"]}),
            json!({"guests": ["Ann <ann@example.com>"]}),
            json!({"guests": many}),
        ] {
            assert_eq!(
                check(INVITE, &invite(bad), &TimeZone::UTC),
                Err(ToolRefusal::Argument("guests"))
            );
        }
        assert_eq!(
            check(INVITE, &invite(json!({"online": "yes"})), &TimeZone::UTC),
            Err(ToolRefusal::Argument("online"))
        );
        assert_eq!(
            check(INVITE, &invite(json!({"bcc": []})), &TimeZone::UTC),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_meeting_over_several_days_is_one_all_day_event_with_its_guests() {
        use super::super::calendar_write::When;
        use zephium_calendar::jiff::civil::Date;
        let args = invite(json!({"start": "2027-06-01", "end": "2027-06-03"}));
        let parsed = parse_invite(&args, &TimeZone::UTC).unwrap();
        let day = |text: &str| text.parse::<Date>().unwrap();
        assert_eq!(
            parsed.event.when,
            When::AllDay {
                first: day("2027-06-01"),
                last: day("2027-06-03"),
            }
        );
        assert_eq!(parsed.guests, ["ann@example.com"]);
        let draft = invite_draft(&parsed, Some("UTC"));
        assert_eq!(
            (draft.start.as_str(), draft.end.as_str()),
            ("2027-06-01", "2027-06-04")
        );
        assert!(draft.all_day);
        assert_eq!(draft.attendees, Some(parsed.guests.clone()));
        assert_eq!(
            when_text(&parsed.event.when),
            "2027-06-01 to 2027-06-03 (all day)"
        );
        assert_eq!(
            check(
                INVITE,
                &invite(json!({"date": "2027-06-01", "end": "2027-06-03"})),
                &TimeZone::UTC
            ),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_change_needs_something_to_change_and_guests_belong_to_the_series() {
        assert_eq!(
            parse_change(&change(json!({}))).err(),
            Some(ToolRefusal::Invalid)
        );
        assert!(parse_change(&change(json!({"guests": ["bob@example.com"]}))).is_ok());
        assert_eq!(
            parse_change(&change(json!({
                "guests": ["bob@example.com"], "scope": "one", "date": "2026-12-08"
            })))
            .err(),
            Some(ToolRefusal::Argument("guests"))
        );
    }

    #[test]
    fn only_a_meeting_the_person_organises_is_changed() {
        let args = parse_change(&change(json!({"title": "New"}))).unwrap();
        let plan =
            |organizer: &str| plan_change(vec![meeting(organizer)], &args, OWN, &TimeZone::UTC);
        assert_eq!(plan("boss@example.com").err(), Some(ToolRefusal::Invalid));
        let kept = plan("Me@example.com").unwrap();
        assert_eq!(kept.guests, ["ann@example.com"]);
        assert!(kept.removed.is_empty());
        // Without new guests the service keeps the stored ones.
        assert_eq!(kept.draft.attendees, None);
        assert_eq!(kept.draft.summary, "New");
    }

    #[test]
    fn a_cancel_checks_its_arguments() {
        let ok = |extra| check(CANCEL, &change(extra), &TimeZone::UTC);
        assert_eq!(ok(json!({})), Ok(()));
        assert_eq!(ok(json!({"note": "x".repeat(1000)})), Ok(()));
        for bad in [
            json!({"note": "x".repeat(1001)}),
            json!({"note": " "}),
            json!({"note": 1}),
        ] {
            assert_eq!(ok(bad), Err(ToolRefusal::Argument("note")));
        }
        assert_eq!(ok(json!({"title": "New"})), Err(ToolRefusal::Invalid));
        for missing in ["uid", "calendar"] {
            assert_eq!(
                ok(json!({ missing: null })),
                Err(ToolRefusal::Argument(missing))
            );
        }
    }

    #[test]
    fn a_cancel_is_for_the_organizer_and_puts_the_note_first() {
        let plan = |organizer: &str, extra| {
            let args = parse_cancel(&change(extra)).unwrap();
            plan_cancel(vec![meeting(organizer)], args, OWN, &TimeZone::UTC)
        };
        assert_eq!(
            plan("boss@example.com", json!({})).err(),
            Some(ToolRefusal::Argument(NOT_ORGANIZER))
        );
        let noted = plan(OWN, json!({"note": "Sick today"})).unwrap();
        assert_eq!(noted.draft.description, "Sick today");
        assert_eq!(noted.guests, ["ann@example.com"]);
        assert_eq!(noted.draft.attendees, None);
    }

    #[test]
    fn a_new_guest_list_names_who_is_removed() {
        let args = parse_change(&change(json!({"guests": ["bob@example.com"]}))).unwrap();
        let plan = plan_change(vec![meeting(OWN)], &args, OWN, &TimeZone::UTC).unwrap();
        assert_eq!(plan.guests, ["bob@example.com"]);
        assert_eq!(plan.removed, ["ann@example.com"]);
        assert_eq!(
            plan.draft.attendees,
            Some(vec!["bob@example.com".to_owned()])
        );
    }

    #[test]
    fn an_all_day_meeting_can_be_moved_and_lengthened() {
        let mut all_day = meeting(OWN);
        all_day.start = EventTime::date("2027-06-01".parse().unwrap());
        all_day.end = EventTime::date("2027-06-02".parse().unwrap());
        let moved = parse_change(&change(json!({"start": "2027-06-05"}))).unwrap();
        let plan = plan_change(vec![all_day.clone()], &moved, OWN, &TimeZone::UTC).unwrap();
        assert!(plan.draft.all_day);
        assert_eq!(
            (plan.draft.start.as_str(), plan.draft.end.as_str()),
            ("2027-06-05", "2027-06-06")
        );
        let longer = parse_change(&change(json!({"end": "2027-06-03"}))).unwrap();
        let plan = plan_change(vec![all_day], &longer, OWN, &TimeZone::UTC).unwrap();
        assert!(plan.draft.all_day);
        assert_eq!(
            (plan.draft.start.as_str(), plan.draft.end.as_str()),
            ("2027-06-01", "2027-06-04")
        );
        assert_eq!(
            check(
                CHANGE,
                &change(json!({"start": "2027-06-01", "end": "2027-06-02T10:00"})),
                &TimeZone::UTC
            ),
            Err(ToolRefusal::Invalid)
        );
        let day_on_timed = parse_change(&change(json!({"start": "2026-12-09"}))).unwrap();
        assert_eq!(
            plan_change(vec![meeting(OWN)], &day_on_timed, OWN, &TimeZone::UTC).err(),
            Some(ToolRefusal::Invalid)
        );
    }
}
