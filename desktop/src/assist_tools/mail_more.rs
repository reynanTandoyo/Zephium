//! Taking a Gmail label off for Ask Zephium and outside apps: `mail_unlabel`
//! (T-1353, `docs/fork-ai-tools.md`). The messages are listed in the label's
//! folder and move to All Mail, so nothing is deleted. Gmail accounts only, and
//! only folders without a role. Adding a label is `mail_copy`.
//!
//! `mail_search_server` (T-1358) searches on the mail server, so mail that is
//! not stored on this computer is found too.
//!
//! `mail_saved_searches`, `mail_saved_search_add`, `mail_saved_search_remove` and
//! `mail_check_new` (T-1361) list and change the searches of the Mail sidebar and
//! refresh the accounts. Their functions are in `mail_ask_saved.rs`. Nothing is
//! deleted: a removed saved search only leaves the sidebar, and a check changes
//! only the folder counts. None of the four has an undo.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use zephium_mail::saved_search::{
    MAX_SAVED_SEARCHES, MAX_SEARCH_NAME_CHARS, MAX_SEARCH_QUERY_CHARS,
};
use zephium_mail::search_query::Day;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview,
    ToolRefusal, ToolRequest, ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{add_mail_change, MailChange, MovedMail};

use super::common::{one_line, spec};
use super::mail_read::{
    grouped_rows, id_text_ok, mail_gate, parse_refs, refs_schema, refusal_of, LIST_BOUND,
};
use crate::mail::ask_saved::{
    ask_account_ids, ask_check_new, ask_saved_search_add, ask_saved_search_count,
    ask_saved_search_remove, ask_saved_searches, NewMailCheck,
};
use crate::mail::ask_search::{ServerFound, ServerSearch};
use crate::mail::{MailErrorV1, MailSavedSearchV1, MailSearchFilterV1};
use crate::mcp_server::tools::mail::{in_parts, PART};

const UNLABEL: &str = "mail_unlabel";
/// Most messages one call names.
const MAX_REFS: usize = 500;
const MAX_FOLDER: usize = 256;
const SEARCH_SERVER: &str = "mail_search_server";
const SAVED_LIST: &str = "mail_saved_searches";
// Not `mail_saved_search_add`: a name with the word `search` is read as a reading
// tool by the contract test (`contract_tests.rs`), and these two change the sidebar.
const SAVED_ADD: &str = "mail_saved_searches_add";
const SAVED_REMOVE: &str = "mail_saved_searches_remove";
const CHECK_NEW: &str = "mail_check_new";
const MAX_ACCOUNT: usize = 64;
const MAX_QUERY: usize = 200;
const MAX_FROM: usize = 64;
const MAX_OFFSET: u64 = 100_000;
/// The keys `mail_search_server` takes, and the same names for the refusal of
/// an unknown key, as `mail_search` names its own.
const SEARCH_KEYS: &[&str] = &[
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
];
const SEARCH_KEYS_TEXT: &str =
    "account, folder, query, from, since, before, has_attachment, flagged, unread_only, offset";
/// Most emails one call lists, before the byte bound.
const PAGE: usize = 100;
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
    Row {
        group: "mail_look",
        action: "saved_searches",
        inner: SAVED_LIST,
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "save_search",
        inner: SAVED_ADD,
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "remove_search",
        inner: SAVED_REMOVE,
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "check_new",
        inner: CHECK_NEW,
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
    let refs = parse_refs(args, MAX_REFS)?;
    let mut accounts: Vec<(String, Vec<u32>)> = Vec::new();
    for reference in refs {
        // Only a message listed in the label's folder carries that number.
        if reference.folder != label {
            return Err(ToolRefusal::Argument("refs"));
        }
        match accounts
            .iter_mut()
            .find(|(account, _)| *account == reference.account)
        {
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
    if !only_keys(args, SEARCH_KEYS) {
        return Err(ToolRefusal::Argument(SEARCH_KEYS_TEXT));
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

/// At most `PAGE` emails from `offset`, in the rows `mail_search` gives, kept
/// within the list bound less `TAIL_ROOM`; then the lines that say what was left
/// out. The next offset counts the emails really written, so none is skipped.
fn found_text(found: &ServerFound, offset: usize) -> String {
    let start = offset.min(found.headers.len());
    let end = (start + PAGE).min(found.headers.len());
    let (rows, shown) = grouped_rows(&found.headers[start..end], LIST_BOUND - TAIL_ROOM);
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

// -- saved searches and the check for new mail (T-1361) ----------------------

/// A checked call of one of the four saved-search and new-mail tools.
#[derive(Debug, Eq, PartialEq)]
enum SavedPlan {
    List,
    Add {
        name: String,
        query: String,
        filter: MailSearchFilterV1,
        everywhere: bool,
    },
    Remove {
        name: String,
    },
    Check {
        account: Option<String>,
    },
}

fn is_saved_tool(name: &str) -> bool {
    matches!(name, SAVED_LIST | SAVED_ADD | SAVED_REMOVE | CHECK_NEW)
}

/// The name of a saved search: required, one line, at most 60 characters.
fn name_arg(args: &Value) -> Result<String, ToolRefusal> {
    text_arg(args, "name", MAX_SEARCH_NAME_CHARS)?.ok_or(ToolRefusal::Argument("name"))
}

/// The search text. It may be left out or be only spaces (then a filter must
/// choose), which `text_arg` would refuse, so that case is checked first.
fn query_arg(args: &Value) -> Result<String, ToolRefusal> {
    match args.get("query") {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(text)) if text.trim().is_empty() => Ok(String::new()),
        Some(_) => {
            text_arg(args, "query", MAX_SEARCH_QUERY_CHARS)?.ok_or(ToolRefusal::Argument("query"))
        }
    }
}

/// The quick filter: `all` when it is left out.
fn filter_arg(args: &Value) -> Result<MailSearchFilterV1, ToolRefusal> {
    match text_arg(args, "filter", 12)?.as_deref() {
        None | Some("all") => Ok(MailSearchFilterV1::All),
        Some("unread") => Ok(MailSearchFilterV1::Unread),
        Some("flagged") => Ok(MailSearchFilterV1::Flagged),
        Some("attachments") => Ok(MailSearchFilterV1::Attachments),
        Some(_) => Err(ToolRefusal::Argument("filter")),
    }
}

/// The checked plan of `tool`, or why it is refused. The schema is closed: a
/// key that is not named is refused, and so is a search with neither a query
/// nor a filter (it would be every message).
fn saved_plan(tool: &str, args: &Value) -> Result<SavedPlan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        SAVED_LIST => &[],
        SAVED_ADD => &["name", "query", "filter", "everywhere"],
        SAVED_REMOVE => &["name"],
        CHECK_NEW => &["account"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(match tool {
        SAVED_LIST => SavedPlan::List,
        SAVED_ADD => {
            let query = query_arg(args)?;
            let filter = filter_arg(args)?;
            if query.is_empty() && filter == MailSearchFilterV1::All {
                return Err(ToolRefusal::Argument("query"));
            }
            SavedPlan::Add {
                name: name_arg(args)?,
                query,
                filter,
                everywhere: flag_arg(args, "everywhere")?,
            }
        }
        SAVED_REMOVE => SavedPlan::Remove {
            name: name_arg(args)?,
        },
        _ => SavedPlan::Check {
            account: match text_arg(args, "account", MAX_ACCOUNT)? {
                Some(id) if !id_text_ok(&id, MAX_ACCOUNT) => {
                    return Err(ToolRefusal::Argument("account"))
                }
                other => other,
            },
        },
    })
}

/// Gates first, then the arguments; shared by the preview and the run.
fn check_saved(
    private: bool,
    enabled: bool,
    tool: &str,
    args: &Value,
) -> Result<SavedPlan, ToolRefusal> {
    mail_gate(private, enabled)?;
    saved_plan(tool, args)
}

/// [`check_saved`] on the live window roster and the `mail.enabled` setting.
fn live_check_saved(tool: &str, args: &Value) -> Result<SavedPlan, ToolRefusal> {
    check_saved(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        tool,
        args,
    )
}

fn filter_word(filter: MailSearchFilterV1) -> &'static str {
    match filter {
        MailSearchFilterV1::All => "all",
        MailSearchFilterV1::Unread => "unread",
        MailSearchFilterV1::Flagged => "flagged",
        MailSearchFilterV1::Attachments => "attachments",
    }
}

fn reads_word(everywhere: bool) -> &'static str {
    if everywhere {
        "every folder"
    } else {
        "inboxes"
    }
}

/// The search text of a card or a line: `none` when there is none.
fn search_text(query: &str) -> String {
    if query.is_empty() {
        "none".to_owned()
    } else {
        one_line(query, MAX_SEARCH_QUERY_CHARS)
    }
}

/// One line per saved search, bounded like any result; the rest is counted.
fn saved_list_text(searches: &[MailSavedSearchV1]) -> String {
    if searches.is_empty() {
        return "No saved searches.".to_owned();
    }
    let mut rows = String::new();
    let mut shown = 0;
    for search in searches {
        let row = format!(
            "{} | search: {} | filter: {} | reads: {}",
            one_line(&search.name, MAX_SEARCH_NAME_CHARS),
            search_text(&search.query),
            filter_word(search.filter),
            reads_word(search.everywhere),
        );
        if rows.len() + row.len() + TAIL_ROOM > MAX_RESULT_BYTES {
            break;
        }
        if !rows.is_empty() {
            rows.push('\n');
        }
        rows.push_str(&row);
        shown += 1;
    }
    let more = searches.len() - shown;
    if more > 0 {
        format!("{rows}\n{more} more not shown.")
    } else {
        rows
    }
}

/// The answer of a check: the accounts refreshed and the folders with unread mail.
fn check_text(check: &NewMailCheck) -> String {
    if check.checked == 0 && check.failed == 0 {
        return "There is no mail account to check.".to_owned();
    }
    let failed = if check.failed > 0 {
        format!(" {} account(s) could not be checked.", check.failed)
    } else {
        String::new()
    };
    format!(
        "Checked {} account(s). {} folder(s) have unread mail.{failed}",
        check.checked, check.unread_folders
    )
}

/// The answer for a busy app or a mail server that did not answer; any other
/// error keeps the refusal it always had.
fn saved_error(error: MailErrorV1) -> Result<String, ToolRefusal> {
    match error {
        MailErrorV1::Busy => Ok("Another mail call is running; try again shortly.".to_owned()),
        MailErrorV1::Timeout | MailErrorV1::Offline => {
            Ok("The mail server did not answer. Try again later.".to_owned())
        }
        other => Err(refusal_of(other)),
    }
}

/// The card of a saved-search or new-mail call. A remove with no search of that
/// name is refused here, so the person is never asked for nothing.
async fn saved_preview(plan: &SavedPlan) -> Result<ToolPreview, ToolRefusal> {
    let (title, rows, items): (&str, Vec<(String, String)>, usize) = match plan {
        SavedPlan::List => ("Saved searches", Vec::new(), 0),
        SavedPlan::Add {
            name,
            query,
            filter,
            everywhere,
        } => (
            "Save search",
            vec![
                ("Name".to_owned(), one_line(name, MAX_SEARCH_NAME_CHARS)),
                ("Search".to_owned(), search_text(query)),
                ("Filter".to_owned(), filter_word(*filter).to_owned()),
                ("Reads".to_owned(), reads_word(*everywhere).to_owned()),
            ],
            1,
        ),
        SavedPlan::Remove { name } => {
            let matches = ask_saved_search_count(name).await.map_err(refusal_of)?;
            if matches == 0 {
                return Err(ToolRefusal::NotFound);
            }
            (
                "Remove saved search",
                vec![
                    ("Name".to_owned(), one_line(name, MAX_SEARCH_NAME_CHARS)),
                    ("Matches".to_owned(), matches.to_string()),
                ],
                matches,
            )
        }
        SavedPlan::Check { account: Some(id) } => {
            let label = crate::mail::ask_account_label(id)
                .await
                .map_err(refusal_of)?;
            (
                "Check for new mail",
                vec![("Account".to_owned(), one_line(&label, 100))],
                1,
            )
        }
        SavedPlan::Check { account: None } => {
            let count = ask_account_ids().await.map_err(refusal_of)?.len();
            (
                "Check for new mail",
                vec![("Accounts".to_owned(), format!("All ({count})"))],
                count,
            )
        }
    };
    Ok(ToolPreview {
        label: title.to_owned(),
        rows,
        body: None,
        items: u32::try_from(items).unwrap_or(u32::MAX),
    })
}

/// The call itself, after the gates and the checks.
async fn saved_run(app: &tauri::AppHandle, plan: &SavedPlan) -> Result<ToolOutput, ToolRefusal> {
    let content = match plan {
        SavedPlan::List => saved_list_text(&ask_saved_searches().await.map_err(refusal_of)?),
        SavedPlan::Add {
            name,
            query,
            filter,
            everywhere,
        } => match ask_saved_search_add(name, query, *filter, *everywhere).await {
            Ok(true) => {
                crate::announce_mail_list(app, "searches");
                format!(
                    "Done: saved search added: {}.",
                    one_line(name, MAX_SEARCH_NAME_CHARS)
                )
            }
            Ok(false) => format!(
                "Nothing was changed: a saved search named {} exists already.",
                one_line(name, MAX_SEARCH_NAME_CHARS)
            ),
            Err(MailErrorV1::TooLarge) => format!(
                "Nothing was changed: there are {MAX_SAVED_SEARCHES} saved searches already. Remove one first."
            ),
            Err(error) => saved_error(error)?,
        },
        SavedPlan::Remove { name } => match ask_saved_search_remove(name).await {
            Ok(0) => return Err(ToolRefusal::NotFound),
            Ok(removed) => {
                crate::announce_mail_list(app, "searches");
                format!(
                    "Done: {removed} saved search(es) removed: {}.",
                    one_line(name, MAX_SEARCH_NAME_CHARS)
                )
            }
            Err(error) => saved_error(error)?,
        },
        SavedPlan::Check { account } => match ask_check_new(app, account.as_deref()).await {
            Ok(check) => check_text(&check),
            Err(error) => saved_error(error)?,
        },
    };
    Ok(ToolOutput {
        content,
        undo: None,
    })
}

fn saved_tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            SAVED_LIST,
            "List the saved searches in the Mail sidebar: name, search text, filter and whether each reads every folder.",
            json!({}),
            &[],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            SAVED_ADD,
            "Save a search as a folder in the Mail sidebar. filter is all, unread, flagged or attachments. everywhere true reads every folder of every account; false reads the inboxes only.",
            json!({
                "name": {"type": "string", "maxLength": MAX_SEARCH_NAME_CHARS},
                "query": {"type": "string", "maxLength": MAX_SEARCH_QUERY_CHARS},
                "filter": {"type": "string", "enum": ["all", "unread", "flagged", "attachments"]},
                "everywhere": {"type": "boolean"}
            }),
            &["name", "query"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            SAVED_REMOVE,
            "Remove the saved search with this name from the Mail sidebar. No mail is deleted.",
            json!({"name": {"type": "string", "maxLength": MAX_SEARCH_NAME_CHARS}}),
            &["name"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            CHECK_NEW,
            "Check the mail server for new mail now, for one account or for all accounts. Answers with how many folders have unread mail.",
            json!({"account": {"type": "string", "maxLength": MAX_ACCOUNT}}),
            &[],
            Source::Mail,
            Risk::Change,
        ),
    ]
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
    let refs = refs_schema(MAX_REFS);
    let day = json!({"type": "string", "maxLength": 10});
    let flag = json!({"type": "boolean"});
    let search = spec(
        SEARCH_SERVER,
        "Search on the mail server, old mail too. Give at least one of query, from, since, before (YYYY-MM-DD), has_attachment, flagged, unread_only. query takes from:, to:, subject:, body:, has:attachment, before: and after:. Rows are grouped under account|folder as: uid | from | subject | date | unread or read; mail_read needs account, folder and uid. Up to 100; the last line gives the next offset.",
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
    let mut specs = vec![unlabel, search];
    specs.extend(saved_tool_specs());
    specs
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
            if is_saved_tool(&request.name) {
                return saved_preview(&live_check_saved(&request.name, &request.args)?).await;
            }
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
            if is_saved_tool(&request.name) {
                let plan = live_check_saved(&request.name, &request.args)?;
                return saved_run(&self.app, &plan).await;
            }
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
    fn unlabel_accepts_short_and_mixed_refs_and_counts_emails() {
        let five_hundred: Vec<u32> = (1..=500).collect();
        let ok = call(json!({
            "refs": [{"account": "m1", "folder": "Work", "uids": five_hundred}],
            "label": "Work",
        }))
        .unwrap();
        assert_eq!(preview_of(&ok).items, 500);

        let five_hundred_one: Vec<u32> = (1..=501).collect();
        assert_eq!(
            call(json!({
                "refs": [{"account": "m1", "folder": "Work", "uids": five_hundred_one}],
                "label": "Work",
            })),
            Err(ToolRefusal::Argument("refs"))
        );

        let mixed = call(json!({
            "refs": [
                {"account": "m1", "folder": "Work", "uids": [1, 2, 1]},
                reference(2),
                reference(3),
            ],
            "label": "Work",
        }))
        .unwrap();
        assert_eq!(mixed.accounts, [("m1".to_owned(), vec![1, 2, 3])]);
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
        assert_eq!(specs.len(), 6);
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
                ToolRefusal::Argument(SEARCH_KEYS_TEXT),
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

    fn hit(account: &str, folder: &str, uid: u32) -> crate::mail::AskHeader {
        crate::mail::AskHeader {
            account: account.to_owned(),
            folder: folder.to_owned(),
            uid,
            from: "Ann".to_owned(),
            subject: "Invoice".to_owned(),
            date: None,
            unread: false,
        }
    }

    /// `count` hits of one folder, uids 1 upwards.
    fn hits(count: u32) -> ServerFound {
        ServerFound {
            headers: (1..=count).map(|uid| hit("m1", "INBOX", uid)).collect(),
            ..ServerFound::default()
        }
    }

    #[test]
    fn a_hundred_hits_come_in_one_answer_with_the_folder_named_once() {
        let text = found_text(&hits(100), 0);
        assert_eq!(text.lines().count(), 101, "{text}");
        assert_eq!(text.matches("m1|INBOX").count(), 1, "{text}");
        assert!(!text.contains("more;"), "{text}");
        assert_eq!(found_text(&ServerFound::default(), 0), "No mail matched.");
    }

    #[test]
    fn a_hundred_and_thirty_hits_say_the_offset_of_the_next_page() {
        let found = hits(130);
        let first = found_text(&found, 0);
        // Heading, 100 rows and the line with the offset.
        assert_eq!(first.lines().count(), 102, "{first}");
        assert!(first.ends_with("30 more; ask with offset 100."), "{first}");
        let second = found_text(&found, 100);
        assert_eq!(second.lines().count(), 31, "{second}");
        assert!(second.starts_with("m1|INBOX\n101 | "), "{second}");
        assert!(!second.contains("more;"), "{second}");
    }

    #[test]
    fn rows_cut_by_the_bound_give_the_offset_of_the_rows_really_written() {
        // About 227 bytes a row, so the bound cuts the page well before 100.
        let long = ServerFound {
            headers: (1..=100)
                .map(|uid| crate::mail::AskHeader {
                    from: "f".repeat(100),
                    subject: "s".repeat(100),
                    ..hit("m1", "INBOX", uid)
                })
                .collect(),
            ..ServerFound::default()
        };
        let first = found_text(&long, 0);
        let shown = first.lines().filter(|line| line.contains(" | ")).count();
        assert!(shown > 0 && shown < 100, "{first}");
        let last = first.lines().last().unwrap();
        assert_eq!(
            last,
            format!("{} more; ask with offset {shown}.", 100 - shown)
        );
        // The next call starts with the first email that was not shown.
        let next = found_text(&long, shown);
        assert!(
            next.lines()
                .nth(1)
                .is_some_and(|row| row.starts_with(&format!("{} | ", shown + 1))),
            "{next}"
        );
    }

    #[test]
    fn two_folders_name_each_folder_once_above_its_emails() {
        let found = ServerFound {
            headers: vec![
                hit("m1", "INBOX", 3),
                hit("m1", "INBOX", 2),
                hit("m1", "Sent", 1),
            ],
            ..ServerFound::default()
        };
        let text = found_text(&found, 0);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[0], "m1|INBOX");
        assert!(lines[1].starts_with("3 | "), "{text}");
        assert!(lines[2].starts_with("2 | "), "{text}");
        assert_eq!(lines[3], "m1|Sent");
        assert!(lines[4].starts_with("1 | "), "{text}");
    }

    #[test]
    fn an_unknown_argument_names_the_allowed_ones_as_mail_search_does() {
        assert_eq!(
            SEARCH_KEYS_TEXT,
            SEARCH_KEYS.join(", "),
            "the names and the keys must agree"
        );
        for args in [
            json!({"account": "m1", "query": "a", "colour": "red"}),
            json!({"account": "m1", "query": "a", "limit": 5}),
        ] {
            assert_eq!(
                search(args.clone()),
                Err(ToolRefusal::Argument(SEARCH_KEYS_TEXT)),
                "{args}"
            );
        }
    }

    fn saved(tool: &str, args: Value) -> Result<SavedPlan, ToolRefusal> {
        check_saved(false, true, tool, &args)
    }

    fn saved_search(
        name: &str,
        query: &str,
        filter: MailSearchFilterV1,
        everywhere: bool,
    ) -> MailSavedSearchV1 {
        MailSavedSearchV1 {
            id: "s1".to_owned(),
            name: name.to_owned(),
            query: query.to_owned(),
            filter,
            everywhere,
        }
    }

    #[test]
    fn saved_search_calls_are_planned_and_closed() {
        assert_eq!(saved(SAVED_LIST, json!({})), Ok(SavedPlan::List));
        assert_eq!(
            saved(
                SAVED_ADD,
                json!({"name": " Unread work ", "query": "from:boss", "filter": "unread", "everywhere": true})
            ),
            Ok(SavedPlan::Add {
                name: "Unread work".to_owned(),
                query: "from:boss".to_owned(),
                filter: MailSearchFilterV1::Unread,
                everywhere: true,
            })
        );
        // A filter alone is a search, so the query may be spaces.
        assert_eq!(
            saved(
                SAVED_ADD,
                json!({"name": "Flagged", "query": "  ", "filter": "flagged"})
            ),
            Ok(SavedPlan::Add {
                name: "Flagged".to_owned(),
                query: String::new(),
                filter: MailSearchFilterV1::Flagged,
                everywhere: false,
            })
        );
        assert_eq!(
            saved(SAVED_REMOVE, json!({"name": "Unread work"})),
            Ok(SavedPlan::Remove {
                name: "Unread work".to_owned()
            })
        );
        assert_eq!(
            saved(CHECK_NEW, json!({})),
            Ok(SavedPlan::Check { account: None })
        );
        assert_eq!(
            saved(CHECK_NEW, json!({"account": "m1"})),
            Ok(SavedPlan::Check {
                account: Some("m1".to_owned())
            })
        );
    }

    #[test]
    fn wrong_saved_search_arguments_are_refused() {
        let too_long_name = "n".repeat(MAX_SEARCH_NAME_CHARS + 1);
        let too_long_query = "q".repeat(MAX_SEARCH_QUERY_CHARS + 1);
        for (tool, args, refusal) in [
            (
                SAVED_ADD,
                json!({"query": "a"}),
                ToolRefusal::Argument("name"),
            ),
            (
                SAVED_ADD,
                json!({"name": too_long_name, "query": "a"}),
                ToolRefusal::Argument("name"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A\nB", "query": "a"}),
                ToolRefusal::Argument("name"),
            ),
            (
                SAVED_ADD,
                json!({"name": 5, "query": "a"}),
                ToolRefusal::Argument("name"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A"}),
                ToolRefusal::Argument("query"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A", "query": too_long_query}),
                ToolRefusal::Argument("query"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A", "query": 7}),
                ToolRefusal::Argument("query"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A", "query": ""}),
                ToolRefusal::Argument("query"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A", "query": "a", "filter": "newest"}),
                ToolRefusal::Argument("filter"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A", "query": "a", "everywhere": "yes"}),
                ToolRefusal::Argument("everywhere"),
            ),
            (
                SAVED_ADD,
                json!({"name": "A", "query": "a", "account": "m1"}),
                ToolRefusal::Invalid,
            ),
            (SAVED_REMOVE, json!({}), ToolRefusal::Argument("name")),
            (
                SAVED_REMOVE,
                json!({"name": ""}),
                ToolRefusal::Argument("name"),
            ),
            (
                SAVED_REMOVE,
                json!({"name": "A", "query": "a"}),
                ToolRefusal::Invalid,
            ),
            (SAVED_LIST, json!({"name": "A"}), ToolRefusal::Invalid),
            (
                CHECK_NEW,
                json!({"account": "m\t1"}),
                ToolRefusal::Argument("account"),
            ),
            (
                CHECK_NEW,
                json!({"account": "a".repeat(65)}),
                ToolRefusal::Argument("account"),
            ),
            (CHECK_NEW, json!({"folder": "INBOX"}), ToolRefusal::Invalid),
        ] {
            assert_eq!(saved(tool, args.clone()), Err(refusal), "{tool} {args}");
        }
    }

    #[test]
    fn saved_search_calls_stop_in_a_private_window_or_when_mail_is_off() {
        for tool in [SAVED_LIST, SAVED_ADD, SAVED_REMOVE, CHECK_NEW] {
            let args = json!({"name": "A", "query": "a"});
            assert_eq!(
                check_saved(true, true, tool, &args),
                Err(ToolRefusal::Private),
                "{tool}"
            );
            assert_eq!(
                check_saved(false, false, tool, &args),
                Err(ToolRefusal::Disabled),
                "{tool}"
            );
        }
    }

    #[test]
    fn the_saved_search_and_new_mail_tools_have_their_risk_and_rows() {
        let specs = tool_specs();
        let risk = |name: &str| {
            specs
                .iter()
                .find(|spec| spec.def.name == name)
                .map(|spec| spec.risk)
        };
        assert_eq!(risk(SAVED_LIST), Some(Risk::ReadPrivate));
        assert_eq!(risk(SAVED_ADD), Some(Risk::Change));
        assert_eq!(risk(SAVED_REMOVE), Some(Risk::Change));
        assert_eq!(risk(CHECK_NEW), Some(Risk::Change));
        for (group, action, inner) in [
            ("mail_look", "saved_searches", SAVED_LIST),
            ("mail_manage", "save_search", SAVED_ADD),
            ("mail_manage", "remove_search", SAVED_REMOVE),
            ("mail_manage", "check_new", CHECK_NEW),
        ] {
            assert!(
                ROWS.iter().any(|row| row.group == group
                    && row.action == action
                    && row.inner == inner
                    && row.outside),
                "{inner}"
            );
        }
    }

    #[test]
    fn saved_search_and_check_answers_say_what_happened() {
        assert_eq!(saved_list_text(&[]), "No saved searches.");
        let list = [
            saved_search(
                "Unread work",
                "from:boss",
                MailSearchFilterV1::Unread,
                false,
            ),
            saved_search("Everything", "", MailSearchFilterV1::All, true),
        ];
        assert_eq!(
            saved_list_text(&list),
            "Unread work | search: from:boss | filter: unread | reads: inboxes\nEverything | search: none | filter: all | reads: every folder"
        );
        assert_eq!(
            check_text(&NewMailCheck::default()),
            "There is no mail account to check."
        );
        assert_eq!(
            check_text(&NewMailCheck {
                checked: 2,
                failed: 0,
                unread_folders: 3,
            }),
            "Checked 2 account(s). 3 folder(s) have unread mail."
        );
        assert_eq!(
            check_text(&NewMailCheck {
                checked: 1,
                failed: 1,
                unread_folders: 0,
            }),
            "Checked 1 account(s). 0 folder(s) have unread mail. 1 account(s) could not be checked."
        );
        assert_eq!(
            saved_error(MailErrorV1::Busy),
            Ok("Another mail call is running; try again shortly.".to_owned())
        );
        assert_eq!(
            saved_error(MailErrorV1::Offline),
            Ok("The mail server did not answer. Try again later.".to_owned())
        );
        assert_eq!(
            saved_error(MailErrorV1::NotFound),
            Err(ToolRefusal::NotFound)
        );
    }
}
