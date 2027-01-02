//! Tools for mail for later (`docs/fork-ai-tools.md`): `mail_snooze`,
//! `mail_unsnooze` and `mail_snoozed` (T-1352), up to 50 messages per call. A
//! snooze moves mail to the Snoozed folder, from where it comes back to the
//! Inbox. It records no undo: `mail_unsnooze` brings a message back. A message
//! without a Message-ID in its stored headers cannot be snoozed; the answer
//! names it. The Mail gates (private window, `mail.enabled`) come first, in the
//! preview and in the run.
//!
//! `mail_scheduled`, `mail_reschedule` and `mail_cancel_scheduled` (T-1356) list
//! and change mail that is sent later. The list has up to 50 messages; a change
//! takes one id and its card shows the recipients, subject and time, never the
//! text. Cancelling deletes the written mail for good, so it always asks.
//!
//! `mail_send_later` (T-1357) takes the arguments of `mail_send` and `send_at`,
//! builds the message as `mail_send` does and plans it. It goes out, so it
//! always asks; the switch for sending without asking does not cover it.

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use serde_json::{json, Value};
use zephium_calendar::jiff::civil::DateTime;
use zephium_calendar::jiff::tz::TimeZone;
use zephium_calendar::jiff::Timestamp;
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{join_bounded, one_line, spec};
use super::mail_read::{id_text_ok, mail_gate, parse_refs, refs_schema, refusal_of};
use crate::mail::ask_later::{
    ask_cancel_scheduled, ask_reschedule, ask_scheduled, ask_scheduled_one, ask_snooze,
    ask_snoozed, ask_unsnooze, AskSnoozed,
};
use crate::mail::scheduled::{schedule_draft, time_ok, MailScheduledV1};
use crate::mail::MailAddressV1;
use crate::mcp_server::tools::mail::in_parts;
use crate::mcp_server::tools::mail_write::{self, parse_send, send_card, send_message};

const SNOOZE: &str = "mail_snooze";
const UNSNOOZE: &str = "mail_unsnooze";
const SNOOZED: &str = "mail_snoozed";
const SCHEDULED: &str = "mail_scheduled";
const RESCHEDULE: &str = "mail_reschedule";
const CANCEL_SCHEDULED: &str = "mail_cancel_scheduled";
const SEND_LATER: &str = "mail_send_later";
/// Most messages one call names, and most the list shows.
const MAX_ITEMS: usize = 50;
/// Most bytes of one snoozed id: account, `:` and Message-ID.
const MAX_ID: usize = 1_040;
/// Most bytes of one scheduled id: `s` and 24 hex digits today.
const MAX_SCHEDULED_ID: usize = 64;
/// The length of `YYYY-MM-DDTHH:MM`.
const UNTIL_LEN: usize = 16;
/// The furthest ahead, in seconds.
const MAX_AHEAD: i64 = zephium_mail::snooze::MAX_SNOOZE_AHEAD_SECS;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_sort",
        action: "snooze",
        inner: "mail_snooze",
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "unsnooze",
        inner: "mail_unsnooze",
        outside: true,
    },
    Row {
        group: "mail_look",
        action: "snoozed",
        inner: "mail_snoozed",
        outside: true,
    },
    Row {
        group: "mail_look",
        action: "scheduled",
        inner: "mail_scheduled",
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "reschedule",
        inner: "mail_reschedule",
        outside: true,
    },
    Row {
        group: "mail_delete",
        action: "cancel_scheduled",
        inner: "mail_cancel_scheduled",
        outside: true,
    },
    Row {
        group: "mail_send",
        action: "later",
        inner: "mail_send_later",
        outside: true,
    },
];

pub(crate) struct MailLaterTools {
    app: tauri::AppHandle,
}

impl MailLaterTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// A checked call.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Plan {
    Snooze {
        refs: Vec<MailRefV1>,
        /// Unix seconds.
        until: u32,
        /// The local time as given.
        text: String,
    },
    /// Account and Message-ID of each message, duplicates merged.
    Unsnooze(Vec<(String, String)>),
    List,
    ScheduledList,
    /// One scheduled message, moved to `send_at` (Unix seconds); `text` is the
    /// local time as given.
    Reschedule {
        id: String,
        send_at: u32,
        text: String,
    },
    CancelScheduled {
        id: String,
    },
    /// A new message, reply or forward to send at `send_at` (Unix seconds);
    /// `text` is the local time as given.
    SendLater {
        call: Box<mail_write::Call>,
        send_at: u32,
        text: String,
    },
}

/// `YYYY-MM-DDTHH:MM` as the Unix second it names in `zone`; `None` for any
/// other shape or a time that does not exist.
fn local_secs(text: &str, zone: &TimeZone) -> Option<i64> {
    let shape = text.len() == UNTIL_LEN
        && text.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            10 => byte == b'T',
            13 => byte == b':',
            _ => byte.is_ascii_digit(),
        });
    if !shape {
        return None;
    }
    Some(
        text.parse::<DateTime>()
            .ok()?
            .to_zoned(zone.clone())
            .ok()?
            .timestamp()
            .as_second(),
    )
}

/// `YYYY-MM-DDTHH:MM` in `zone`, between a minute and a year after `now`.
fn until_of(text: &str, zone: &TimeZone, now: i64) -> Option<u32> {
    let at = local_secs(text, zone)?;
    (at >= now + 60 && at <= now + MAX_AHEAD)
        .then(|| u32::try_from(at).ok())
        .flatten()
}

/// `YYYY-MM-DDTHH:MM` in `zone` for a Unix second; empty when out of range.
fn local_time(secs: i64, zone: &TimeZone) -> String {
    Timestamp::from_second(secs)
        .map(|at| {
            at.to_zoned(zone.clone())
                .strftime("%Y-%m-%dT%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// The id of one scheduled message: letters and digits, bounded.
fn scheduled_id(args: &Value) -> Result<String, ToolRefusal> {
    args.get("id")
        .and_then(Value::as_str)
        .filter(|id| {
            id_text_ok(id, MAX_SCHEDULED_ID) && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .map(str::to_owned)
        .ok_or(ToolRefusal::Argument("id"))
}

fn list_arg<'a>(args: &'a Value, key: &'static str) -> Result<&'a Vec<Value>, ToolRefusal> {
    args.get(key)
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty() && list.len() <= MAX_ITEMS)
        .ok_or(ToolRefusal::Argument(key))
}

/// The `send_at` of a call, checked as the Mail command checks it: not in the
/// past, a year at most. The text is the local time as given.
fn send_time(args: &Value, zone: &TimeZone, now: i64) -> Result<(u32, String), ToolRefusal> {
    let text = args
        .get("send_at")
        .and_then(Value::as_str)
        .ok_or(ToolRefusal::Argument("send_at"))?;
    let send_at = local_secs(text, zone)
        .and_then(|at| u32::try_from(at).ok())
        .filter(|at| time_ok(*at, now).is_some())
        .ok_or(ToolRefusal::Argument("send_at"))?;
    Ok((send_at, text.to_owned()))
}

/// The plan of `mail_send_later`: everything but `send_at` is checked as
/// `mail_send` checks it, unknown keys included.
fn send_later_plan(args: &Value, zone: &TimeZone, now: i64) -> Result<Plan, ToolRefusal> {
    let mut rest = args.as_object().ok_or(ToolRefusal::Invalid)?.clone();
    rest.remove("send_at");
    let call = parse_send(&Value::Object(rest))?;
    let (send_at, text) = send_time(args, zone, now)?;
    Ok(Plan::SendLater {
        call: Box::new(call),
        send_at,
        text,
    })
}

/// The checked plan of `tool`, or why it is refused. No gate, no store.
fn plan(tool: &str, args: &Value, zone: &TimeZone, now: i64) -> Result<Plan, ToolRefusal> {
    if tool == SEND_LATER {
        return send_later_plan(args, zone, now);
    }
    let allowed: &[&str] = match tool {
        SNOOZE => &["refs", "until"],
        UNSNOOZE => &["ids"],
        SNOOZED | SCHEDULED => &[],
        RESCHEDULE => &["id", "send_at"],
        CANCEL_SCHEDULED => &["id"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(match tool {
        SNOOZE => {
            let refs = parse_refs(args, MAX_ITEMS)?;
            let text = args
                .get("until")
                .and_then(Value::as_str)
                .ok_or(ToolRefusal::Argument("until"))?;
            Plan::Snooze {
                refs,
                until: until_of(text, zone, now).ok_or(ToolRefusal::Argument("until"))?,
                text: text.to_owned(),
            }
        }
        UNSNOOZE => {
            let mut seen = HashSet::new();
            let mut ids = Vec::new();
            for value in list_arg(args, "ids")? {
                let (account, message_id) = value
                    .as_str()
                    .filter(|id| id_text_ok(id, MAX_ID))
                    .and_then(|id| id.split_once(':'))
                    .filter(|(account, message_id)| !account.is_empty() && !message_id.is_empty())
                    .ok_or(ToolRefusal::Argument("ids"))?;
                if seen.insert((account, message_id)) {
                    ids.push((account.to_owned(), message_id.to_owned()));
                }
            }
            Plan::Unsnooze(ids)
        }
        RESCHEDULE => {
            let id = scheduled_id(args)?;
            let (send_at, text) = send_time(args, zone, now)?;
            Plan::Reschedule { id, send_at, text }
        }
        CANCEL_SCHEDULED => Plan::CancelScheduled {
            id: scheduled_id(args)?,
        },
        SCHEDULED => Plan::ScheduledList,
        SNOOZED => Plan::List,
        _ => return Err(ToolRefusal::Invalid),
    })
}

/// Gates first, then the arguments; shared by the preview and the run.
fn check(
    private: bool,
    enabled: bool,
    tool: &str,
    args: &Value,
    zone: &TimeZone,
    now: i64,
) -> Result<Plan, ToolRefusal> {
    mail_gate(private, enabled)?;
    plan(tool, args, zone, now)
}

/// [`check`] on the live window roster, setting, time zone and clock.
fn live_check(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        tool,
        args,
        &TimeZone::system(),
        Timestamp::now().as_second(),
    )
}

/// Counts and the time, never a subject or a sender. A change of one scheduled
/// message has its own card ([`scheduled_card`]).
fn card(plan: &Plan) -> ToolPreview {
    let (label, count, until) = match plan {
        Plan::Snooze { refs, text, .. } => ("Snooze mail", refs.len(), Some(text)),
        Plan::Unsnooze(ids) => ("End snooze", ids.len(), None),
        Plan::List => ("List snoozed mail", 0, None),
        Plan::ScheduledList => ("List scheduled mail", 0, None),
        Plan::Reschedule { text, .. } => ("Move scheduled mail", 1, Some(text)),
        Plan::CancelScheduled { .. } => ("Delete scheduled mail", 1, None),
        Plan::SendLater { text, .. } => ("Send this email later", 1, Some(text)),
    };
    let mut rows = Vec::new();
    if count > 0 {
        rows.push(("Messages".to_owned(), count.to_string()));
    }
    if let Some(until) = until {
        rows.push(("Until".to_owned(), until.replace('T', " ")));
    }
    ToolPreview {
        label: label.to_owned(),
        rows,
        body: None,
        items: u32::try_from(count).unwrap_or(u32::MAX),
    }
}

/// The card of `mail_send` with the time it goes out.
fn later_card(mut preview: ToolPreview, plan: &Plan, time: &str) -> ToolPreview {
    preview.label = card(plan).label;
    preview
        .rows
        .push(("Time".to_owned(), time.replace('T', " ")));
    preview
}

/// The card of a change to one scheduled message: its recipients, subject and
/// time, and for a cancel that the text is deleted. The subject is the header,
/// never the text of the mail.
fn scheduled_card(plan: &Plan, found: &MailScheduledV1, zone: &TimeZone) -> ToolPreview {
    let time = match plan {
        Plan::Reschedule { text, .. } => text.clone(),
        _ => local_time(i64::from(found.send_at), zone),
    };
    let mut rows = vec![
        ("Recipient".to_owned(), addresses(&found.to)),
        ("Subject".to_owned(), subject_text(&found.subject)),
        ("Time".to_owned(), time.replace('T', " ")),
    ];
    if matches!(plan, Plan::CancelScheduled { .. }) {
        rows.push((
            "Deletes".to_owned(),
            "The text of the mail, for good".to_owned(),
        ));
    }
    ToolPreview {
        label: card(plan).label,
        rows,
        body: None,
        items: 1,
    }
}

/// The addresses of the To line, comma-separated and bounded.
fn addresses(to: &[MailAddressV1]) -> String {
    if to.is_empty() {
        return "(none in To)".to_owned();
    }
    let joined: Vec<&str> = to.iter().map(|address| address.email.as_str()).collect();
    one_line(&joined.join(", "), 300)
}

/// The subject on one line, or a plain word when it has none.
fn subject_text(subject: &str) -> String {
    let text = one_line(subject, 200);
    if text.is_empty() {
        "(no subject)".to_owned()
    } else {
        text
    }
}

/// The messages grouped by account and folder: one group is one server call.
fn groups(refs: &[MailRefV1]) -> Vec<(String, String, Vec<u32>)> {
    let mut groups: Vec<(String, String, Vec<u32>)> = Vec::new();
    for reference in refs {
        match groups.iter_mut().find(|(account, folder, _)| {
            *account == reference.account && *folder == reference.folder
        }) {
            Some((_, _, uids)) => uids.push(reference.uid),
            None => groups.push((
                reference.account.clone(),
                reference.folder.clone(),
                vec![reference.uid],
            )),
        }
    }
    groups
}

/// The answer of a snooze: how many moved, and which had no Message-ID.
fn snoozed_text(done: usize, without: &[String], rest_not_done: bool) -> String {
    let mut out = format!("Done: {done} message(s) snoozed.");
    if !without.is_empty() {
        out.push_str(&format!(
            " Not snoozed, no Message-ID stored: {}.",
            without.join(", ")
        ));
    }
    if rest_not_done {
        out.push_str(" The rest was not done.");
    }
    out
}

/// One line per snoozed message; `id` is what `mail_unsnooze` takes.
fn line(entry: &AskSnoozed, zone: &TimeZone) -> String {
    let until = local_time(i64::from(entry.until), zone);
    format!(
        "id={}:{} | until {until} | {} | {}",
        entry.account,
        entry.message_id,
        one_line(&entry.from, 100),
        one_line(&entry.subject, 150)
    )
}

/// One line per scheduled message; `id` is what `mail_reschedule` and
/// `mail_cancel_scheduled` take.
fn scheduled_line(entry: &MailScheduledV1, zone: &TimeZone) -> String {
    format!(
        "id={} | account={} | to {} | subject {} | at {}",
        entry.id,
        entry.account,
        addresses(&entry.to),
        subject_text(&entry.subject),
        local_time(i64::from(entry.send_at), zone)
    )
}

fn answer(content: String) -> ToolOutput {
    ToolOutput {
        content,
        undo: None,
    }
}

async fn run_plan(
    app: &tauri::AppHandle,
    plan: &Plan,
    request: &ToolRequest,
) -> Result<ToolOutput, ToolRefusal> {
    match plan {
        Plan::Snooze { refs, until, .. } => {
            // `(uid, folder)` of the messages that stayed.
            let without = Mutex::new(Vec::new());
            let result = in_parts(
                groups(refs),
                &request.done,
                |(_, _, uids)| uids.len(),
                |(account, folder, uids)| {
                    let without = &without;
                    async move {
                        let stayed = ask_snooze(app, &account, &folder, &uids, *until).await?;
                        let mut without = without.lock().unwrap_or_else(|e| e.into_inner());
                        without.extend(
                            stayed
                                .into_iter()
                                .map(|uid| format!("uid {uid} in {}", one_line(&folder, 100))),
                        );
                        Ok::<_, crate::mail::MailErrorV1>(())
                    }
                },
            )
            .await;
            let without = without.into_inner().unwrap_or_else(|e| e.into_inner());
            let done = request
                .done
                .load(Ordering::Relaxed)
                .saturating_sub(without.len());
            match result {
                Ok(()) => Ok(answer(snoozed_text(done, &without, false))),
                Err(error) if done == 0 => Err(refusal_of(error)),
                Err(_) => Ok(answer(snoozed_text(done, &without, true))),
            }
        }
        Plan::Unsnooze(ids) => {
            let result =
                in_parts(
                    ids.clone(),
                    &request.done,
                    |_| 1,
                    |(account, message_id)| async move {
                        ask_unsnooze(app, &account, &message_id).await
                    },
                )
                .await;
            let done = request.done.load(Ordering::Relaxed);
            match result {
                Ok(()) => Ok(answer(format!(
                    "Done: {done} message(s) back in the Inbox."
                ))),
                Err(error) if done == 0 => Err(refusal_of(error)),
                Err(_) => Ok(answer(format!(
                    "Done: {done} message(s) back in the Inbox; the rest was not done."
                ))),
            }
        }
        Plan::List => {
            let zone = TimeZone::system();
            let lines: Vec<String> = ask_snoozed(MAX_ITEMS)
                .await
                .map_err(refusal_of)?
                .iter()
                .map(|entry| line(entry, &zone))
                .collect();
            Ok(answer(if lines.is_empty() {
                "No snoozed mail.".to_owned()
            } else {
                join_bounded(&lines)
            }))
        }
        Plan::ScheduledList => {
            let zone = TimeZone::system();
            let lines: Vec<String> = ask_scheduled(MAX_ITEMS)
                .await
                .map_err(refusal_of)?
                .iter()
                .map(|entry| scheduled_line(entry, &zone))
                .collect();
            Ok(answer(if lines.is_empty() {
                "No scheduled mail.".to_owned()
            } else {
                join_bounded(&lines)
            }))
        }
        Plan::Reschedule { id, send_at, text } => {
            ask_reschedule(app, id.clone(), *send_at)
                .await
                .map_err(refusal_of)?;
            Ok(answer(format!(
                "Done: the scheduled mail is now set for {}.",
                text.replace('T', " ")
            )))
        }
        Plan::CancelScheduled { id } => {
            ask_cancel_scheduled(app, id.clone())
                .await
                .map_err(refusal_of)?;
            Ok(answer(
                "Done: the scheduled mail was deleted with its text and will not be sent."
                    .to_owned(),
            ))
        }
        Plan::SendLater {
            call,
            send_at,
            text,
        } => {
            let (account, draft) = send_message((**call).clone()).await?;
            schedule_draft(app, account, &draft, *send_at)
                .await
                .map_err(refusal_of)?;
            Ok(answer(format!(
                "Done: the email will be sent at {}.",
                text.replace('T', " ")
            )))
        }
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let refs = refs_schema(MAX_ITEMS);
    let ids = json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_ITEMS,
        "items": {"type": "string", "maxLength": MAX_ID}
    });
    let mut specs = vec![
        spec(
            SNOOZE,
            "Snooze up to 50 emails until a local time YYYY-MM-DDTHH:MM, at most a year ahead.",
            json!({"refs": refs, "until": {"type": "string", "maxLength": UNTIL_LEN, "description": "YYYY-MM-DDTHH:MM"}}),
            &["refs", "until"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            UNSNOOZE,
            "Bring snoozed emails back to the Inbox now. Use ids from mail_snoozed.",
            json!({"ids": ids}),
            &["ids"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            SNOOZED,
            "List up to 50 snoozed emails, soonest first.",
            json!({}),
            &[],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            SCHEDULED,
            "List up to 50 emails still waiting to be sent later, soonest first.",
            json!({}),
            &[],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            RESCHEDULE,
            "Move a scheduled email to a local time YYYY-MM-DDTHH:MM, at most a year ahead. Ids come from mail_scheduled.",
            json!({
                "id": {"type": "string", "maxLength": MAX_SCHEDULED_ID},
                "send_at": {"type": "string", "maxLength": UNTIL_LEN}
            }),
            &["id", "send_at"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            CANCEL_SCHEDULED,
            "Cancel a scheduled email: its text is deleted for good. Ids come from mail_scheduled.",
            json!({"id": {"type": "string", "maxLength": MAX_SCHEDULED_ID}}),
            &["id"],
            Source::Mail,
            Risk::Destructive,
        ),
    ];
    specs.extend(send_later_spec());
    specs
}

/// `mail_send` with `send_at`.
fn send_later_spec() -> Option<ToolSpec> {
    let mut later = mail_write::send_spec()?;
    later.def.name = SEND_LATER.to_owned();
    later.def.description = "Send an email at a local time YYYY-MM-DDTHH:MM, at most a year \
         ahead, after the person approves it. Other arguments as for mail_send."
        .to_owned();
    later.def.schema["properties"]["send_at"] = json!({"type": "string", "maxLength": UNTIL_LEN});
    later.def.schema["required"] = json!(["body", "send_at"]);
    Some(later)
}

impl AppTools for MailLaterTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let plan = live_check(&request.name, &request.args)?;
            match &plan {
                // The card names the scheduled mail, so it is read first.
                Plan::Reschedule { id, .. } | Plan::CancelScheduled { id } => {
                    let found = ask_scheduled_one(id).await.map_err(refusal_of)?;
                    Ok(scheduled_card(&plan, &found, &TimeZone::system()))
                }
                Plan::SendLater { call, text, .. } => {
                    Ok(later_card(send_card((**call).clone()).await?, &plan, text))
                }
                _ => Ok(card(&plan)),
            }
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let plan = live_check(&request.name, &request.args)?;
            run_plan(&self.app, &plan, request).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2027-01-01T00:00 UTC.
    const NOW: i64 = 1_798_761_600;

    fn planned(tool: &str, args: Value) -> Result<Plan, ToolRefusal> {
        plan(tool, &args, &TimeZone::UTC, NOW)
    }

    fn reference(uid: u32) -> Value {
        json!({"account": "m1", "folder": "INBOX", "uid": uid})
    }

    #[test]
    fn a_snooze_time_is_local_and_a_minute_to_a_year_ahead() {
        let at = |text| until_of(text, &TimeZone::UTC, NOW);
        assert_eq!(at("2027-01-01T00:01"), u32::try_from(NOW + 60).ok());
        assert!(at("2027-12-31T23:59").is_some());
        for bad in [
            "2027-01-01T00:00",
            "2026-12-31T23:59",
            "2028-02-01T00:00",
            "2027-01-02 09:00",
            "2027-01-02T09:00Z",
            "2027-13-01T09:00",
            "tomorrow",
            "",
        ] {
            assert_eq!(at(bad), None, "{bad}");
        }
    }

    #[test]
    fn missing_wrong_and_too_long_arguments_are_refused() {
        let until = "2027-01-02T09:00";
        let many: Vec<Value> = (1..=51).map(reference).collect();
        for (args, name) in [
            (json!({"until": until}), "refs"),
            (json!({"refs": [], "until": until}), "refs"),
            (json!({"refs": many, "until": until}), "refs"),
            (json!({"refs": [reference(1)]}), "until"),
            (json!({"refs": [reference(1)], "until": 5}), "until"),
        ] {
            assert_eq!(planned(SNOOZE, args), Err(ToolRefusal::Argument(name)));
        }
        for args in [
            json!({}),
            json!({"ids": []}),
            json!({"ids": "m1:a@x"}),
            json!({"ids": [5]}),
            json!({"ids": ["a@x"]}),
            json!({"ids": ["m1:"]}),
            json!({"ids": [format!("m1:{}", "a".repeat(MAX_ID))]}),
            json!({"ids": vec!["m1:a@x"; 51]}),
        ] {
            assert_eq!(planned(UNSNOOZE, args), Err(ToolRefusal::Argument("ids")));
        }
        assert_eq!(
            planned(SNOOZED, json!({"limit": 1})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_private_window_and_mail_off_are_refused_first() {
        let run =
            |private, enabled| check(private, enabled, SNOOZED, &json!({}), &TimeZone::UTC, NOW);
        assert_eq!(run(true, true), Err(ToolRefusal::Private));
        assert_eq!(run(false, false), Err(ToolRefusal::Disabled));
        assert_eq!(run(false, true), Ok(Plan::List));
    }

    #[test]
    fn a_good_call_plans_and_its_card_counts_the_messages() {
        let plan = planned(
            SNOOZE,
            json!({"refs": [reference(1), reference(1), reference(2)], "until": "2027-01-02T09:00"}),
        )
        .unwrap();
        assert_eq!(card(&plan).items, 2);
        let ids = planned(UNSNOOZE, json!({"ids": ["m1:a@x", "m1:a@x"]})).unwrap();
        assert_eq!(
            ids,
            Plan::Unsnooze(vec![("m1".to_owned(), "a@x".to_owned())])
        );
        assert_eq!(card(&ids).items, 1);
    }

    #[test]
    fn snooze_accepts_short_and_mixed_refs_up_to_fifty_emails() {
        let until = "2027-01-02T09:00";
        let fifty: Vec<u32> = (1..=50).collect();
        let ok = planned(
            SNOOZE,
            json!({"refs": [{"account": "m1", "folder": "INBOX", "uids": fifty}], "until": until}),
        )
        .unwrap();
        assert_eq!(card(&ok).items, 50);

        let fifty_one: Vec<u32> = (1..=51).collect();
        assert_eq!(
            planned(
                SNOOZE,
                json!({"refs": [{"account": "m1", "folder": "INBOX", "uids": fifty_one}], "until": until}),
            ),
            Err(ToolRefusal::Argument("refs"))
        );

        let mixed = planned(
            SNOOZE,
            json!({"refs": [
                {"account": "m1", "folder": "INBOX", "uids": [1, 2, 1]},
                reference(2),
                reference(3),
            ], "until": until}),
        )
        .unwrap();
        assert_eq!(card(&mixed).items, 3);
    }

    #[test]
    fn the_answer_names_mail_without_a_message_id() {
        let text = snoozed_text(1, &["uid 7 in INBOX".to_owned()], false);
        assert!(text.contains("1 message(s) snoozed"));
        assert!(text.contains("uid 7 in INBOX"));
    }

    #[test]
    fn a_scheduled_id_is_letters_and_digits_and_bounded() {
        let long = "s".repeat(MAX_SCHEDULED_ID + 1);
        for bad in ["", "s 1", "s1-2", "s1\n", long.as_str()] {
            assert_eq!(
                planned(CANCEL_SCHEDULED, json!({"id": bad})),
                Err(ToolRefusal::Argument("id")),
                "{bad}"
            );
        }
        for args in [json!({}), json!({"id": 5})] {
            assert_eq!(
                planned(CANCEL_SCHEDULED, args),
                Err(ToolRefusal::Argument("id"))
            );
        }
        assert_eq!(
            planned(CANCEL_SCHEDULED, json!({"id": "s1", "until": "x"})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            planned(CANCEL_SCHEDULED, json!({"id": "s0a1"})),
            Ok(Plan::CancelScheduled {
                id: "s0a1".to_owned()
            })
        );
    }

    #[test]
    fn a_new_time_is_local_and_checked_by_time_ok() {
        let at = |text: &str| planned(RESCHEDULE, json!({"id": "s0a1", "send_at": text}));
        // 2027-01-02T09:00 UTC is one day and nine hours after NOW.
        assert_eq!(
            at("2027-01-02T09:00"),
            Ok(Plan::Reschedule {
                id: "s0a1".to_owned(),
                send_at: 1_798_880_400,
                text: "2027-01-02T09:00".to_owned(),
            })
        );
        for bad in [
            "2026-12-31T23:00",
            "2028-06-01T00:00",
            "2027-01-02 09:00",
            "2027-01-02T09:00Z",
            "tomorrow",
            "",
        ] {
            assert_eq!(at(bad), Err(ToolRefusal::Argument("send_at")), "{bad}");
        }
        assert_eq!(
            planned(RESCHEDULE, json!({"id": "s0a1"})),
            Err(ToolRefusal::Argument("send_at"))
        );
        assert_eq!(
            planned(RESCHEDULE, json!({"id": "s0a1", "send_at": 5})),
            Err(ToolRefusal::Argument("send_at"))
        );
    }

    #[test]
    fn the_scheduled_list_takes_no_arguments_and_its_card_shows_no_text() {
        assert_eq!(planned(SCHEDULED, json!({})), Ok(Plan::ScheduledList));
        assert_eq!(
            planned(SCHEDULED, json!({"limit": 1})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(card(&Plan::ScheduledList).items, 0);
        let to = vec![
            MailAddressV1 {
                name: None,
                email: "a@example.test".to_owned(),
            },
            MailAddressV1 {
                name: Some("Bea".to_owned()),
                email: "b@example.test".to_owned(),
            },
        ];
        assert_eq!(addresses(&to), "a@example.test, b@example.test");
        assert_eq!(addresses(&[]), "(none in To)");
        assert_eq!(subject_text("  "), "(no subject)");
        assert_eq!(subject_text("Hi\r\nthere"), "Hi there");
        let found = MailScheduledV1 {
            id: "s0a1".to_owned(),
            account: "m1".to_owned(),
            send_at: 1_798_880_400,
            subject: "Hi".to_owned(),
            to,
            attempts: 0,
            failure: None,
            stopped: false,
        };
        let preview = scheduled_card(
            &Plan::CancelScheduled {
                id: "s0a1".to_owned(),
            },
            &found,
            &TimeZone::UTC,
        );
        assert_eq!(preview.items, 1);
        assert_eq!(
            preview.rows,
            vec![
                (
                    "Recipient".to_owned(),
                    "a@example.test, b@example.test".to_owned()
                ),
                ("Subject".to_owned(), "Hi".to_owned()),
                ("Time".to_owned(), "2027-01-02 09:00".to_owned()),
                (
                    "Deletes".to_owned(),
                    "The text of the mail, for good".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn cancelling_deletes_the_text_so_it_always_asks() {
        let spec = tool_specs()
            .into_iter()
            .find(|spec| spec.def.name == CANCEL_SCHEDULED)
            .unwrap();
        assert_eq!(spec.risk, Risk::Destructive);
        assert!(spec.def.description.contains("deleted"));
        assert!(ROWS
            .iter()
            .any(|row| row.group == "mail_delete" && row.inner == CANCEL_SCHEDULED));
    }

    #[test]
    fn send_later_takes_the_arguments_of_send_and_a_time() {
        let spec = send_later_spec().unwrap();
        assert_eq!(spec.risk, Risk::Outward);
        assert_eq!(spec.def.schema["additionalProperties"], json!(false));
        assert!(spec.def.schema["properties"].get("forward_of").is_some());

        let good = json!({
            "to": ["a@example.test"], "subject": "Hi", "body": "b",
            "send_at": "2027-01-02T09:00"
        });
        assert!(matches!(
            planned(SEND_LATER, good.clone()),
            Ok(Plan::SendLater {
                send_at: 1_798_880_400,
                ..
            })
        ));
        for (key, value, refusal) in [
            ("send_at", Value::Null, ToolRefusal::Argument("send_at")),
            ("send_at", json!(5), ToolRefusal::Argument("send_at")),
            (
                "send_at",
                json!("2026-12-31T23:00"),
                ToolRefusal::Argument("send_at"),
            ),
            (
                "send_at",
                json!("2028-06-01T00:00"),
                ToolRefusal::Argument("send_at"),
            ),
            ("to", json!([]), ToolRefusal::Argument("to")),
            ("bcc", json!([]), ToolRefusal::Invalid),
        ] {
            let mut args = good.clone();
            args[key] = value;
            assert_eq!(planned(SEND_LATER, args), Err(refusal), "{key}");
        }
        let run =
            |private, enabled| check(private, enabled, SEND_LATER, &good, &TimeZone::UTC, NOW);
        assert_eq!(run(true, true), Err(ToolRefusal::Private));
        assert_eq!(run(false, false), Err(ToolRefusal::Disabled));
    }

    #[test]
    fn the_send_later_card_is_the_send_card_and_the_time() {
        let plan = planned(
            SEND_LATER,
            json!({
                "to": ["a@example.test"], "subject": "Hi", "body": "b",
                "send_at": "2027-01-02T09:00"
            }),
        )
        .unwrap();
        let send = ToolPreview {
            label: "Send this email".to_owned(),
            rows: vec![("To".to_owned(), "a@example.test".to_owned())],
            body: Some("b".to_owned()),
            items: 1,
        };
        let preview = later_card(send, &plan, "2027-01-02T09:00");
        assert_eq!(preview.label, "Send this email later");
        assert_eq!(
            preview.rows.last(),
            Some(&("Time".to_owned(), "2027-01-02 09:00".to_owned()))
        );
        assert_eq!(preview.body.as_deref(), Some("b"));
        assert_eq!(preview.items, 1);
    }
}
