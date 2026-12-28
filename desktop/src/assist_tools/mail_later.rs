//! Tools for mail for later (`docs/fork-ai-tools.md`): `mail_snooze`,
//! `mail_unsnooze` and `mail_snoozed` (T-1352), up to 50 messages per call. A
//! snooze moves mail to the Snoozed folder, from where it comes back to the
//! Inbox. It records no undo: `mail_unsnooze` brings a message back. A message
//! without a Message-ID in its stored headers cannot be snoozed; the answer
//! names it. The Mail gates (private window, `mail.enabled`) come first, in the
//! preview and in the run.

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
use super::mail_read::{id_text_ok, mail_gate, parse_ref, refusal_of};
use crate::mail::ask_later::{ask_snooze, ask_snoozed, ask_unsnooze, AskSnoozed};
use crate::mcp_server::tools::mail::in_parts;

const SNOOZE: &str = "mail_snooze";
const UNSNOOZE: &str = "mail_unsnooze";
const SNOOZED: &str = "mail_snoozed";
/// Most messages one call names, and most the list shows.
const MAX_ITEMS: usize = 50;
/// Most bytes of one snoozed id: account, `:` and Message-ID.
const MAX_ID: usize = 1_040;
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
        group: "mail_sort",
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
}

/// `YYYY-MM-DDTHH:MM` in `zone`, between a minute and a year after `now`.
fn until_of(text: &str, zone: &TimeZone, now: i64) -> Option<u32> {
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
    let at = text
        .parse::<DateTime>()
        .ok()?
        .to_zoned(zone.clone())
        .ok()?
        .timestamp()
        .as_second();
    (at >= now + 60 && at <= now + MAX_AHEAD)
        .then(|| u32::try_from(at).ok())
        .flatten()
}

fn list_arg<'a>(args: &'a Value, key: &'static str) -> Result<&'a Vec<Value>, ToolRefusal> {
    args.get(key)
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty() && list.len() <= MAX_ITEMS)
        .ok_or(ToolRefusal::Argument(key))
}

/// The checked plan of `tool`, or why it is refused. No gate, no store.
fn plan(tool: &str, args: &Value, zone: &TimeZone, now: i64) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        SNOOZE => &["refs", "until"],
        UNSNOOZE => &["ids"],
        SNOOZED => &[],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(match tool {
        SNOOZE => {
            let mut refs: Vec<MailRefV1> = Vec::new();
            for value in list_arg(args, "refs")? {
                let reference = parse_ref(value)?;
                if !refs.contains(&reference) {
                    refs.push(reference);
                }
            }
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
        _ => Plan::List,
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

/// Counts and the time, never a subject or a sender.
fn card(plan: &Plan) -> ToolPreview {
    let (label, count, until) = match plan {
        Plan::Snooze { refs, text, .. } => ("Snooze mail", refs.len(), Some(text)),
        Plan::Unsnooze(ids) => ("End snooze", ids.len(), None),
        Plan::List => ("List snoozed mail", 0, None),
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
    let until = Timestamp::from_second(i64::from(entry.until))
        .map(|at| {
            at.to_zoned(zone.clone())
                .strftime("%Y-%m-%dT%H:%M")
                .to_string()
        })
        .unwrap_or_default();
    format!(
        "id={}:{} | until {until} | {} | {}",
        entry.account,
        entry.message_id,
        one_line(&entry.from, 100),
        one_line(&entry.subject, 150)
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
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let refs = json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_ITEMS,
        "items": {
            "type": "object",
            "properties": {
                "account": {"type": "string", "maxLength": 64},
                "folder": {"type": "string", "maxLength": 256},
                "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
            },
            "required": ["account", "folder", "uid"],
            "additionalProperties": false
        }
    });
    let ids = json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_ITEMS,
        "items": {"type": "string", "maxLength": MAX_ID}
    });
    vec![
        spec(
            SNOOZE,
            "Snooze up to 50 emails until a local time YYYY-MM-DDTHH:MM, at most a year ahead.",
            json!({"refs": refs, "until": {"type": "string", "maxLength": UNTIL_LEN}}),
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
    ]
}

impl AppTools for MailLaterTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move { Ok(card(&live_check(&request.name, &request.args)?)) })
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
    fn the_answer_names_mail_without_a_message_id() {
        let text = snoozed_text(1, &["uid 7 in INBOX".to_owned()], false);
        assert!(text.contains("1 message(s) snoozed"));
        assert!(text.contains("uid 7 in INBOX"));
    }
}
