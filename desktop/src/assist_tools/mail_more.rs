//! Taking a Gmail label off for Ask Zephium and outside apps: `mail_unlabel`
//! (T-1353, `docs/fork-ai-tools.md`). The messages are listed in the label's
//! folder and move to All Mail, so nothing is deleted. Gmail accounts only, and
//! only folders without a role. Adding a label is `mail_copy`.
//!
//! `mail_search_server` (T-1358) searches on the mail server, so mail that is
//! not stored on this computer is found too.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use zephium_mail::search_query::Day;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{add_mail_change, MailChange, MovedMail};

use super::common::{one_line, spec};
use super::mail_read::{header_row, id_text_ok, mail_gate, parse_ref, refusal_of};
use crate::mail::ask_search::{ServerFound, ServerSearch};
use crate::mail::MailErrorV1;
use crate::mcp_server::tools::mail::{in_parts, PART};

const UNLABEL: &str = "mail_unlabel";
/// Most messages one call names.
const MAX_REFS: usize = 500;
const MAX_FOLDER: usize = 256;
const SEARCH_SERVER: &str = "mail_search_server";
const MAX_ACCOUNT: usize = 64;
const MAX_QUERY: usize = 200;
const MAX_FROM: usize = 64;
const MAX_OFFSET: u64 = 100_000;
/// Most headers of one call.
const PAGE: usize = 50;
/// Bytes kept back for the lines after the rows.
const TAIL_ROOM: usize = 400;
/// The answer for an account that cannot do it.
const NOT_GMAIL: &str = "Nothing was changed: a label can only be taken off in a Gmail account whose All Mail folder is shown to mail programs.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_sort",
        action: "unlabel",
        inner: "mail_unlabel",
        outside: true,
    },
    Row {
        group: "mail_look",
        action: "search_server",
        inner: "mail_search_server",
        outside: true,
    },
];

pub(crate) struct MailMoreTools {
    app: tauri::AppHandle,
}

impl MailMoreTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// A checked call.
#[derive(Debug, Eq, PartialEq)]
struct Plan {
    label: String,
    /// The messages of each account, duplicates merged.
    accounts: Vec<(String, Vec<u32>)>,
}

impl Plan {
    fn count(&self) -> usize {
        self.accounts.iter().map(|(_, uids)| uids.len()).sum()
    }
}

/// Gates first, then the arguments; shared by the preview and the run.
fn check(private: bool, enabled: bool, tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    mail_gate(private, enabled)?;
    if tool != UNLABEL || !only_keys(args, &["refs", "label"]) {
        return Err(ToolRefusal::Invalid);
    }
    let label = str_arg(args, "label", MAX_FOLDER)
        .filter(|label| id_text_ok(label, MAX_FOLDER))
        .ok_or(ToolRefusal::Argument("label"))?;
    let list = args
        .get("refs")
        .and_then(Value::as_array)
        .filter(|list| !list.is_empty() && list.len() <= MAX_REFS)
        .ok_or(ToolRefusal::Argument("refs"))?;
    let mut accounts: Vec<(String, Vec<u32>)> = Vec::new();
    for value in list {
        let reference = parse_ref(value)?;
        // Only a message listed in the label's folder carries that number.
        if reference.folder != label {
            return Err(ToolRefusal::Argument("refs"));
        }
        match accounts
            .iter_mut()
            .find(|(account, _)| *account == reference.account)
        {
            Some((_, uids)) if uids.contains(&reference.uid) => {}
            Some((_, uids)) => uids.push(reference.uid),
            None => accounts.push((reference.account, vec![reference.uid])),
        }
    }
    Ok(Plan { label, accounts })
}

fn live_check(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        tool,
        args,
    )
}

/// A checked server search and the rows to skip.
#[derive(Debug, Eq, PartialEq)]
struct SearchPlan {
    search: ServerSearch,
    offset: usize,
}

fn flag_arg(args: &Value, key: &'static str) -> Result<bool, ToolRefusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(ToolRefusal::Argument(key)),
    }
}

fn text_arg(args: &Value, key: &'static str, max: usize) -> Result<Option<String>, ToolRefusal> {
    match opt_str_arg(args, key, max).map_err(|_| ToolRefusal::Argument(key))? {
        Some(text) if text.chars().any(char::is_control) => Err(ToolRefusal::Argument(key)),
        other => Ok(other),
    }
}

fn day_arg(args: &Value, key: &'static str) -> Result<Option<Day>, ToolRefusal> {
    text_arg(args, key, 10)?
        .map(|text| Day::parse(&text).ok_or(ToolRefusal::Argument(key)))
        .transpose()
}

fn day_text(key: &str, day: Day) -> String {
    format!("{key}:{:04}-{:02}-{:02}", day.year, day.month, day.day)
}

/// Gates first, then the arguments, as `check` does for `mail_unlabel`.
fn check_search(private: bool, enabled: bool, args: &Value) -> Result<SearchPlan, ToolRefusal> {
    mail_gate(private, enabled)?;
    if !only_keys(
        args,
        &[
            "account",
            "folder",
            "query",
            "from",
            "since",
            "before",
            "has_attachment",
            "flagged",
            "unread_only",
            "offset",
        ],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let account = str_arg(args, "account", MAX_ACCOUNT)
        .filter(|account| id_text_ok(account, MAX_ACCOUNT))
        .ok_or(ToolRefusal::Argument("account"))?
        .to_owned();
    let folder = text_arg(args, "folder", MAX_FOLDER)?;
    let words = text_arg(args, "query", MAX_QUERY)?;
    let from = text_arg(args, "from", MAX_FROM)?.map(|from| from.replace('"', ""));
    let since = day_arg(args, "since")?;
    let before = day_arg(args, "before")?;
    let has_attachment = flag_arg(args, "has_attachment")?;
    let flagged = flag_arg(args, "flagged")?;
    let unread_only = flag_arg(args, "unread_only")?;
    let offset = match args.get("offset") {
        None | Some(Value::Null) => 0,
        Some(_) => {
            uint_arg(args, "offset", 0, MAX_OFFSET).ok_or(ToolRefusal::Argument("offset"))?
        }
    };

    // The filters come first: the engine keeps only the first eight words.
    let mut parts = Vec::new();
    if let Some(from) = from.filter(|from| !from.trim().is_empty()) {
        parts.push(format!("from:\"{from}\""));
    }
    parts.extend(since.map(|day| day_text("after", day)));
    parts.extend(before.map(|day| day_text("before", day)));
    if has_attachment {
        parts.push("has:attachment".to_owned());
    }
    parts.extend(words.filter(|words| !words.trim().is_empty()));
    if parts.is_empty() {
        if !flagged && !unread_only {
            return Err(ToolRefusal::Argument("query"));
        }
        // Every message: the flags are filtered from the headers.
        parts.push("after:1970-01-01".to_owned());
    }
    Ok(SearchPlan {
        search: ServerSearch {
            account,
            folder,
            query: parts.join(" "),
            has_attachment,
            flagged,
            unread_only,
        },
        offset: usize::try_from(offset).map_err(|_| ToolRefusal::Argument("offset"))?,
    })
}

fn live_check_search(args: &Value) -> Result<SearchPlan, ToolRefusal> {
    check_search(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        args,
    )
}

/// At most 50 rows from `offset`, then the lines that say what was left out.
fn found_text(found: &ServerFound, offset: usize) -> String {
    let mut rows = String::new();
    let mut shown = 0;
    for header in found.headers.iter().skip(offset).take(PAGE) {
        let row = header_row(header);
        if rows.len() + row.len() + TAIL_ROOM > MAX_RESULT_BYTES {
            break;
        }
        if !rows.is_empty() {
            rows.push('\n');
        }
        rows.push_str(&row);
        shown += 1;
    }
    let mut lines = vec![if shown > 0 {
        rows
    } else if found.timed_out && found.headers.is_empty() {
        "The mail server took longer than 60 seconds. Name a folder or a date range and try again."
            .to_owned()
    } else {
        "No mail matched.".to_owned()
    }];
    if found.timed_out && !found.headers.is_empty() {
        lines.push("The search stopped after 60 seconds.".to_owned());
    }
    if found.unsearched > 0 {
        lines.push(format!(
            "Not searched: {} folder(s); name one in folder.",
            found.unsearched
        ));
    }
    if found.capped {
        lines.push(
            "Only the newest hits of a folder were looked at; narrow with dates or words."
                .to_owned(),
        );
    }
    let more = found.headers.len().saturating_sub(offset + shown);
    if more > 0 {
        lines.push(format!("{more} more; ask with offset {}.", offset + shown));
    }
    lines.join("\n")
}

async fn run_search(plan: &SearchPlan) -> Result<ToolOutput, ToolRefusal> {
    let content = match crate::mail::ask_search::ask_search_server(&plan.search).await {
        Ok(found) => found_text(&found, plan.offset),
        Err(MailErrorV1::Busy) => "Another mail search is running; try again shortly.".to_owned(),
        Err(MailErrorV1::Timeout | MailErrorV1::Offline) => {
            "The mail server did not answer. Try again later.".to_owned()
        }
        Err(error) => return Err(refusal_of(error)),
    };
    Ok(ToolOutput {
        content,
        undo: None,
    })
}

fn preview_of(plan: &Plan) -> ToolPreview {
    ToolPreview {
        label: "Remove label".to_owned(),
        rows: vec![
            ("Messages".to_owned(), plan.count().to_string()),
            ("Label".to_owned(), one_line(&plan.label, 100)),
        ],
        body: None,
        items: u32::try_from(plan.count()).unwrap_or(u32::MAX),
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let refs = json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_REFS,
        "items": {
            "type": "object",
            "properties": {
                "account": {"type": "string", "maxLength": 64},
                "folder": {"type": "string", "maxLength": MAX_FOLDER},
                "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
            },
            "required": ["account", "folder", "uid"],
            "additionalProperties": false
        }
    });
    let day = json!({"type": "string", "maxLength": 10});
    let flag = json!({"type": "boolean"});
    let search = spec(
        SEARCH_SERVER,
        "Search on the mail server, old mail too. Give at least one of query, from, since, before (YYYY-MM-DD), has_attachment, flagged, unread_only.",
        json!({
            "account": {"type": "string", "maxLength": MAX_ACCOUNT},
            "folder": {"type": "string", "maxLength": MAX_FOLDER},
            "query": {"type": "string", "maxLength": MAX_QUERY},
            "from": {"type": "string", "maxLength": MAX_FROM},
            "since": day,
            "before": day,
            "has_attachment": flag,
            "flagged": flag,
            "unread_only": flag,
            "offset": {"type": "integer", "minimum": 0, "maximum": MAX_OFFSET}
        }),
        &["account"],
        Source::Mail,
        Risk::ReadPrivate,
    );
    let unlabel = spec(
        UNLABEL,
        "Take a Gmail label off up to 500 emails listed in that label's folder. They stay in All Mail.",
        json!({"refs": refs, "label": {"type": "string", "maxLength": MAX_FOLDER}}),
        &["refs", "label"],
        Source::Mail,
        Risk::Change,
    );
    vec![unlabel, search]
}

fn done_text(done: usize, rest_not_done: bool) -> String {
    let rest = if rest_not_done {
        " The rest was not done."
    } else {
        ""
    };
    format!("Done: label removed from {done} message(s); they stay in All Mail.{rest}")
}

/// The answer for a call of which nothing was done.
fn nothing_done(error: MailErrorV1) -> Result<ToolOutput, ToolRefusal> {
    match error {
        MailErrorV1::Unsupported => Ok(ToolOutput {
            content: NOT_GMAIL.to_owned(),
            undo: None,
        }),
        // The folder has a role, is one of Gmail's own or does not exist.
        MailErrorV1::InvalidInput => Err(ToolRefusal::Argument("label")),
        other => Err(refusal_of(other)),
    }
}

impl AppTools for MailMoreTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            if request.name == SEARCH_SERVER {
                live_check_search(&request.args)?;
                return Ok(ToolPreview {
                    label: "Search the mail server".to_owned(),
                    ..ToolPreview::default()
                });
            }
            Ok(preview_of(&live_check(&request.name, &request.args)?))
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            if request.name == SEARCH_SERVER {
                return run_search(&live_check_search(&request.args)?).await;
            }
            let plan = live_check(&request.name, &request.args)?;
            let parts: Vec<(&str, &[u32])> = plan
                .accounts
                .iter()
                .flat_map(|(account, uids)| {
                    uids.chunks(PART).map(move |part| (account.as_str(), part))
                })
                .collect();
            let (app, label, changed) = (&self.app, plan.label.as_str(), &request.changed);
            let result = in_parts(
                parts,
                &request.done,
                |(_, uids)| uids.len(),
                |(account, uids)| async move {
                    let moved =
                        crate::mail::ask_tools::ask_unlabel(app, account, label, uids).await?;
                    // Noted part by part, so Stop keeps the undo of what ran.
                    if let Some((to, places)) = moved.filter(|(_, places)| !places.is_empty()) {
                        add_mail_change(
                            changed,
                            MailChange::Moved(MovedMail {
                                account: account.to_owned(),
                                from: label.to_owned(),
                                to,
                                places,
                            }),
                        );
                    }
                    Ok(())
                },
            )
            .await;
            let done = request.done.load(Ordering::Relaxed);
            match result {
                Err(error) if done == 0 => nothing_done(error),
                result => Ok(ToolOutput {
                    content: done_text(done, result.is_err()),
                    undo: None,
                }),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(uid: u32) -> Value {
        json!({"account": "m1", "folder": "Work", "uid": uid})
    }

    fn call(args: Value) -> Result<Plan, ToolRefusal> {
        check(false, true, UNLABEL, &args)
    }

    #[test]
    fn a_good_call_is_planned_and_counted() {
        let plan =
            call(json!({"refs": [reference(1), reference(1), reference(2)], "label": "Work"}))
                .unwrap();
        assert_eq!(plan.accounts, [("m1".to_owned(), vec![1, 2])]);
        let preview = preview_of(&plan);
        assert_eq!(preview.items, 2);
        assert_eq!(
            preview.rows,
            [
                ("Messages".to_owned(), "2".to_owned()),
                ("Label".to_owned(), "Work".to_owned()),
            ]
        );
    }

    #[test]
    fn missing_wrong_and_too_long_arguments_are_refused() {
        let good = json!([reference(1)]);
        let many: Vec<Value> = (1..=501).map(reference).collect();
        for (args, refusal) in [
            (json!({"refs": good}), ToolRefusal::Argument("label")),
            (
                json!({"refs": good, "label": 5}),
                ToolRefusal::Argument("label"),
            ),
            (
                json!({"refs": good, "label": "f".repeat(257)}),
                ToolRefusal::Argument("label"),
            ),
            (json!({"label": "Work"}), ToolRefusal::Argument("refs")),
            (
                json!({"refs": [], "label": "Work"}),
                ToolRefusal::Argument("refs"),
            ),
            (
                json!({"refs": many, "label": "Work"}),
                ToolRefusal::Argument("refs"),
            ),
            (
                json!({"refs": good, "label": "Other"}),
                ToolRefusal::Argument("refs"),
            ),
            (
                json!({"refs": good, "label": "Work", "permanent": true}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(call(args.clone()), Err(refusal), "{args}");
        }
    }

    #[test]
    fn a_private_window_and_the_feature_off_come_first() {
        let junk = json!({"junk": 1});
        assert_eq!(check(true, true, UNLABEL, &junk), Err(ToolRefusal::Private));
        assert_eq!(
            check(false, false, UNLABEL, &junk),
            Err(ToolRefusal::Disabled)
        );
    }

    #[test]
    fn the_tool_is_a_change_and_in_the_sort_group() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].risk, Risk::Change);
        assert_eq!(specs[0].def.schema["additionalProperties"], json!(false));
        assert!(ROWS
            .iter()
            .any(|row| row.inner == UNLABEL && row.group == "mail_sort" && row.outside));
    }

    fn search(args: Value) -> Result<SearchPlan, ToolRefusal> {
        check_search(false, true, &args)
    }

    #[test]
    fn a_server_search_is_planned_with_the_filters_first() {
        let plan = search(json!({
            "account": "m1", "query": "invoice", "from": "ann", "since": "2025-01-01",
            "before": "2026-01-01", "has_attachment": true, "offset": 50
        }))
        .unwrap();
        assert_eq!(
            plan.search.query,
            "from:\"ann\" after:2025-01-01 before:2026-01-01 has:attachment invoice"
        );
        assert_eq!(plan.offset, 50);
        let flagged = search(json!({"account": "m1", "flagged": true})).unwrap();
        assert_eq!(flagged.search.query, "after:1970-01-01");
    }

    #[test]
    fn wrong_server_search_arguments_are_refused() {
        for (args, refusal) in [
            (json!({"query": "a"}), ToolRefusal::Argument("account")),
            (json!({"account": "m1"}), ToolRefusal::Argument("query")),
            (
                json!({"account": "m1", "folder": "Work"}),
                ToolRefusal::Argument("query"),
            ),
            (
                json!({"account": "m1", "query": "q".repeat(201)}),
                ToolRefusal::Argument("query"),
            ),
            (
                json!({"account": "m1", "from": "f".repeat(65)}),
                ToolRefusal::Argument("from"),
            ),
            (
                json!({"account": "m1", "since": "last year"}),
                ToolRefusal::Argument("since"),
            ),
            (
                json!({"account": "m1", "before": 2025}),
                ToolRefusal::Argument("before"),
            ),
            (
                json!({"account": "m1", "flagged": "yes"}),
                ToolRefusal::Argument("flagged"),
            ),
            (
                json!({"account": "m1", "query": "a", "offset": -1}),
                ToolRefusal::Argument("offset"),
            ),
            (
                json!({"account": "m1", "query": "a", "limit": 5}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(search(args.clone()), Err(refusal), "{args}");
        }
        assert_eq!(
            check_search(true, true, &json!({})),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            check_search(false, false, &json!({})),
            Err(ToolRefusal::Disabled)
        );
    }

    #[test]
    fn a_long_result_is_paged_and_says_how_many_are_left() {
        let found = ServerFound {
            headers: (1..=60)
                .map(|uid| crate::mail::AskHeader {
                    account: "m1".to_owned(),
                    folder: "INBOX".to_owned(),
                    uid,
                    from: "Ann".to_owned(),
                    subject: "Invoice".to_owned(),
                    date: None,
                    unread: false,
                })
                .collect(),
            ..ServerFound::default()
        };
        let first = found_text(&found, 0);
        assert_eq!(first.lines().count(), 51);
        assert!(first.ends_with("10 more; ask with offset 50."));
        assert_eq!(found_text(&found, 50).lines().count(), 10);
        assert_eq!(found_text(&ServerFound::default(), 0), "No mail matched.");
    }
}
