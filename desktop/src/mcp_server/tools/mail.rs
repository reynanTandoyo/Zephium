//! Mail list tools for outside AI apps (T-1057): `mail_accounts`,
//! `mail_folders` and `mail_list`. They only browse what Mail already holds
//! on this computer (the cache, no network); reading one message and searching
//! stay with the Ask tools' shapes. Every call passes the same admission as
//! the Mail commands inside `crate::mail::ask_tools`: Private while a private
//! window is in front (DEC-008), Disabled while Mail is off. Results carry ids
//! and header fields only (no To, Cc, Bcc, text, attachment or secret), and the
//! line format of `mail_list` is the one `mail_search` uses, so a later
//! `mail_read` takes the ids as they are. Mail text is untrusted data.
//!
//! Diagnostics are written by the `ask_*` functions (outcome only); nothing
//! here logs an address, a folder, a subject or an argument.
//!
//! [`McpLabelTools`] is the one change here (T-1072): `mail_label` copies
//! messages into another folder of their account, so the originals stay.

#![cfg(feature = "work-product")]

use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};
use zephium_core::work::model::WorkModelTool;
use zephium_ipc::page_assist::{MailRefV1, MailScopeV1};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::run_part;

use crate::assist_tools::common::{join_bounded, join_bounded_within, one_line};
use crate::assist_tools::common::{mail_account, mail_folder, mail_refs};
use crate::mail::ask_tools::{
    ask_copy, ask_folders, ask_folders_counted, ask_named_accounts, ask_recent, AskAccount,
    AskFolder,
};
use crate::mail::{AskHeader, MailErrorV1};

const ACCOUNTS: &str = "mail_accounts";
const FOLDERS: &str = "mail_folders";
const LIST: &str = "mail_list";
const MAX_ACCOUNT: usize = 128;
const MAX_FOLDER: usize = 512;
const MAX_ADDRESS_CHARS: usize = 254;
const SUBJECT_CHARS: usize = 100;
const FROM_CHARS: usize = 100;
const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: u64 = 50;
const LABEL: &str = "mail_label";
/// Most messages one `mail_label` call names.
const MAX_REFS: usize = 500;
/// Most messages one server call changes (T-1345).
pub(crate) const PART: usize = 50;
/// The id bounds of a message reference, as the Ask Mail tools have them.
const MAX_REF_ACCOUNT: usize = 64;
const MAX_REF_FOLDER: usize = 256;
/// Most headers one `ask_recent` call gives (`MAX_ASK_RECENT` in desktop/src/mail.rs).
const SOURCE_MAX_RECENT: usize = 50;
/// What a folder line says while its counts are not known.
const NOT_COUNTED: &str = "not counted yet";

pub(crate) const ROWS: &[Row] = &[
    Row {
        group: "mail_find",
        action: "accounts",
        inner: "mail_accounts",
        outside: true,
    },
    Row {
        group: "mail_find",
        action: "folders",
        inner: "mail_folders",
        outside: true,
    },
    Row {
        group: "mail_find",
        action: "list",
        inner: "mail_list",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "label",
        inner: "mail_label",
        outside: true,
    },
];

/// The mail list tools of the AI apps server, registered in the catalog.
pub(crate) struct McpMailTools;

// -- arguments ---------------------------------------------------------------

#[derive(Clone, Debug, Eq, PartialEq)]
struct ListArgs {
    account: String,
    folder: String,
    before_uid: Option<u32>,
    limit: usize,
    unread_only: bool,
}

/// A required id of an account or folder: 1 to `max` characters, no control
/// character at all (a line break and a tab included), so it can be echoed on
/// one line and handed back unchanged.
fn id_arg(args: &Value, key: &'static str, max: usize) -> Result<String, ToolRefusal> {
    let text = match args.get(key) {
        Some(Value::String(_)) => {
            opt_str_arg(args, key, max).map_err(|_| ToolRefusal::Argument(key))?
        }
        _ => None,
    };
    text.filter(|text| !text.chars().any(char::is_control))
        .ok_or(ToolRefusal::Argument(key))
}

fn parse_accounts(args: &Value) -> Result<(), ToolRefusal> {
    // An empty object or `null` is what a tool without arguments is called with.
    match args {
        Value::Null => Ok(()),
        Value::Object(object) if object.is_empty() => Ok(()),
        _ => Err(ToolRefusal::Invalid),
    }
}

fn parse_folders(args: &Value) -> Result<String, ToolRefusal> {
    if !only_keys(args, &["account"]) {
        return Err(ToolRefusal::Invalid);
    }
    id_arg(args, "account", MAX_ACCOUNT)
}

fn parse_list(args: &Value) -> Result<ListArgs, ToolRefusal> {
    if !only_keys(
        args,
        &["account", "folder", "before_uid", "limit", "unread_only"],
    ) {
        return Err(ToolRefusal::Invalid);
    }
    let before_uid = match args.get("before_uid") {
        None | Some(Value::Null) => None,
        Some(_) => {
            let uid = uint_arg(args, "before_uid", 1, u64::from(u32::MAX))
                .ok_or(ToolRefusal::Argument("before_uid"))?;
            Some(u32::try_from(uid).map_err(|_| ToolRefusal::Argument("before_uid"))?)
        }
    };
    let limit = match args.get("limit") {
        None | Some(Value::Null) => DEFAULT_LIMIT,
        Some(_) => usize::try_from(
            uint_arg(args, "limit", 1, MAX_LIMIT).ok_or(ToolRefusal::Argument("limit"))?,
        )
        .map_err(|_| ToolRefusal::Argument("limit"))?,
    };
    let unread_only = match args.get("unread_only") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err(ToolRefusal::Argument("unread_only")),
    };
    Ok(ListArgs {
        account: id_arg(args, "account", MAX_ACCOUNT)?,
        folder: id_arg(args, "folder", MAX_FOLDER)?,
        before_uid,
        limit,
        unread_only,
    })
}

// -- output ------------------------------------------------------------------

fn date_text(seconds: Option<i64>) -> String {
    seconds
        .and_then(|s| zephium_calendar::jiff::Timestamp::from_second(s).ok())
        .map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

/// `<account>|<folder>|<uid> | <from> | <subject> | <date> | <unread or read>`
/// on one line, exactly the `mail_search` format. The ids are what `mail_read`
/// takes; sender and subject are mail text, so they are put on one line and cut.
fn header_row(header: &AskHeader) -> String {
    format!(
        "{}|{}|{} | {} | {} | {} | {}",
        header.account,
        header.folder,
        header.uid,
        one_line(&header.from, FROM_CHARS),
        one_line(&header.subject, SUBJECT_CHARS),
        date_text(header.date),
        if header.unread { "unread" } else { "read" },
    )
}

/// The rows to ask the source for: one more than the limit, but never more than
/// `ask_recent` gives in one call.
fn rows_asked(limit: usize) -> usize {
    (limit + 1).min(SOURCE_MAX_RECENT)
}

/// What follows the rows shown, when rows are left out of the list.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Ending {
    /// One row more than the limit came.
    More,
    /// The source could not be asked for one row more and gave all it could.
    MayBeMore,
}

/// `rows` came for `asked` rows; `limit` of them are shown. `None` when the list
/// is complete.
fn ending(rows: usize, limit: usize, asked: usize) -> Option<Ending> {
    if rows > limit {
        Some(Ending::More)
    } else if asked <= limit && rows == asked {
        Some(Ending::MayBeMore)
    } else {
        None
    }
}

/// The last line of a list with rows after it. `before_uid` is the uid of the
/// last row shown, which is what the next page takes.
fn more_line(last_shown: u32) -> String {
    format!("(there are more; ask for the next ones with before_uid {last_shown})")
}

const MAY_BE_MORE: &str = "(there may be more)";

/// The newest `limit` rows within `bound` bytes, and the line that ends them when
/// rows follow. The room for that line is kept back before the rows are joined.
/// The notice for rows cut by the bound counts inside `bound` too.
fn list_text_within(headers: &[AskHeader], limit: usize, asked: usize, bound: usize) -> String {
    if headers.is_empty() {
        return "No messages.".to_owned();
    }
    let closing = ending(headers.len(), limit, asked);
    let reserve = match closing {
        Some(Ending::More) => more_line(u32::MAX).len() + 1,
        Some(Ending::MayBeMore) => MAY_BE_MORE.len() + 1,
        None => 0,
    };
    let lines: Vec<String> = headers.iter().take(limit).map(header_row).collect();
    let rows = join_bounded_within(&lines, bound - reserve);
    match closing {
        None => rows,
        Some(Ending::MayBeMore) => format!("{rows}\n{MAY_BE_MORE}"),
        Some(Ending::More) => {
            // The rows that were joined whole, in order. A row the bound cut is
            // not among them, so the next page must start from it.
            let shown = lines
                .iter()
                .zip(rows.split('\n'))
                .take_while(|(line, part)| line.as_str() == *part)
                .count();
            let last = match shown {
                // Nothing fit: the next page starts at the first row, whose uid
                // is excluded, so one more than that uid includes it.
                0 => headers[0].uid.saturating_add(1),
                n => headers[n - 1].uid,
            };
            format!("{rows}\n{}", more_line(last))
        }
    }
}

const STALE_LINE: &str = "These messages are from saved mail and may be out of date.";

/// [`list_text_within`] for the result bound, with one last line when the server
/// was not read. The room for that line is kept back before the rows are joined,
/// so the rows and the cache line together stay within the result bound.
fn recent_text(headers: &[AskHeader], limit: usize, asked: usize, from_cache: bool) -> String {
    if !from_cache {
        return list_text_within(headers, limit, asked, MAX_RESULT_BYTES);
    }
    let room = MAX_RESULT_BYTES - (STALE_LINE.len() + 1);
    format!(
        "{}\n{STALE_LINE}",
        list_text_within(headers, limit, asked, room)
    )
}

/// `account_id | address | shown name`, one line per account (the name only
/// when it differs), and below it one line per saved folder: `  path | role or -`.
fn accounts_text(accounts: &[(AskAccount, Vec<AskFolder>)]) -> String {
    if accounts.is_empty() {
        return "No mail accounts.".to_owned();
    }
    let mut lines = Vec::new();
    for (account, folders) in accounts {
        let mut line = format!(
            "{} | {}",
            account.id,
            one_line(&account.email, MAX_ADDRESS_CHARS)
        );
        if account.name != account.email {
            line.push_str(" | ");
            line.push_str(&one_line(&account.name, MAX_ADDRESS_CHARS));
        }
        lines.push(line);
        lines.extend(
            folders
                .iter()
                .filter(|folder| !folder.path.chars().any(char::is_control))
                .map(|folder| format!("  {} | {}", folder.path, folder.role.unwrap_or("-"))),
        );
    }
    join_bounded(&lines)
}

/// `path | role or - | N messages, N unread`, one line per folder, or `not counted
/// yet` while the counts are not known. Only `0 messages` means an empty folder. A
/// path with a control character is left out: it could not be handed back to
/// `mail_list`.
fn folders_text(folders: &[AskFolder]) -> String {
    let lines: Vec<String> = folders
        .iter()
        .filter(|folder| !folder.path.chars().any(char::is_control))
        .map(|folder| {
            let counts = match (folder.counts_known, folder.total, folder.unread) {
                (true, Some(total), Some(unread)) => {
                    format!("{total} messages, {unread} unread")
                }
                _ => NOT_COUNTED.to_owned(),
            };
            format!(
                "{} | {} | {counts}",
                folder.path,
                folder.role.unwrap_or("-")
            )
        })
        .collect();
    if lines.is_empty() {
        return "No folders.".to_owned();
    }
    join_bounded(&lines)
}

// -- specs -------------------------------------------------------------------

fn spec(name: &str, description: &str, properties: Value, required: &[&str]) -> ToolSpec {
    ToolSpec {
        def: WorkModelTool {
            name: name.to_owned(),
            description: description.to_owned(),
            schema: json!({
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            }),
            strict: false,
        },
        source: Source::Mail,
        risk: Risk::ReadPrivate,
    }
}

pub(crate) fn tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            ACCOUNTS,
            "List the person's mail accounts as: account_id | address | name, each followed by its folders as: path | role. mail_folders is needed only for message counts.",
            json!({}),
            &[],
        ),
        spec(
            FOLDERS,
            "List the folders of one mail account, one per line as: path | role or - | how many messages, how many unread. Only \"0 messages\" means a folder is empty; \"not counted yet\" means unknown. Use the path with mail_list.",
            json!({
                "account": {"type": "string", "maxLength": MAX_ACCOUNT}
            }),
            &["account"],
        ),
        spec(
            LIST,
            "List the newest messages of one folder already stored on this computer, newest first. Headers only, one per line as: account|folder|uid | from | subject | date | unread or read. Use those three ids with mail_read. To see older messages pass before_uid with the smallest uid of the previous page.",
            json!({
                "account": {"type": "string", "maxLength": MAX_ACCOUNT},
                "folder": {"type": "string", "maxLength": MAX_FOLDER},
                "before_uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX},
                "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT},
                "unread_only": {"type": "boolean"}
            }),
            &["account", "folder"],
        ),
    ]
}

// -- preview and run ---------------------------------------------------------

/// Private first, then switched off, then the arguments. Pure: the preview and
/// the run both start here, so neither touches the cache for a refused call.
/// The label names no folder, address or subject.
fn check(
    private: bool,
    enabled: bool,
    tool: &str,
    args: &Value,
) -> Result<ToolPreview, ToolRefusal> {
    if private {
        return Err(ToolRefusal::Private);
    }
    if !enabled {
        return Err(ToolRefusal::Disabled);
    }
    let mut preview = ToolPreview::default();
    match tool {
        ACCOUNTS => {
            parse_accounts(args)?;
            preview.label = "List your mail accounts".to_owned();
        }
        FOLDERS => {
            parse_folders(args)?;
            preview.label = "List the folders of a mail account".to_owned();
        }
        LIST => {
            let list = parse_list(args)?;
            preview.label = format!("List {} messages in a folder", list.limit);
        }
        _ => return Err(ToolRefusal::Invalid),
    }
    Ok(preview)
}

/// Private and Disabled stay themselves, bad input is `Invalid`, an account that
/// is gone is `NotFound`, anything else is `Unavailable`.
fn refusal_of(error: MailErrorV1) -> ToolRefusal {
    match error {
        MailErrorV1::Private => ToolRefusal::Private,
        MailErrorV1::Disabled => ToolRefusal::Disabled,
        MailErrorV1::InvalidInput => ToolRefusal::Invalid,
        MailErrorV1::NotFound => ToolRefusal::NotFound,
        _ => ToolRefusal::Unavailable,
    }
}

impl AppTools for McpMailTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let mut preview = check(
                crate::private_window::private_in_front(),
                crate::mail::ask_enabled(),
                &request.name,
                &request.args,
            )?;
            // The real account and folder, never what the model wrote.
            let (account, folder) = match request.name.as_str() {
                FOLDERS => (Some(parse_folders(&request.args)?), None),
                LIST => {
                    let list = parse_list(&request.args)?;
                    (Some(list.account), Some(list.folder))
                }
                _ => (None, None),
            };
            if let Some(named) = account {
                let id = mail_account(&named).await?;
                let label = crate::mail::ask_account_label(&id)
                    .await
                    .map_err(refusal_of)?;
                preview
                    .rows
                    .push(("Account".to_owned(), one_line(&label, SUBJECT_CHARS)));
                if let Some(named) = folder {
                    let path = mail_folder(&id, &named).await?;
                    preview
                        .rows
                        .push(("Folder".to_owned(), one_line(&path, SUBJECT_CHARS)));
                }
            }
            Ok(preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            check(
                crate::private_window::private_in_front(),
                crate::mail::ask_enabled(),
                &request.name,
                &request.args,
            )?;
            let content = match request.name.as_str() {
                ACCOUNTS => {
                    let mut listed = Vec::new();
                    for account in ask_named_accounts().await.map_err(refusal_of)? {
                        let folders = ask_folders(&account.id).await.map_err(refusal_of)?;
                        listed.push((account, folders));
                    }
                    accounts_text(&listed)
                }
                FOLDERS => {
                    let account = mail_account(&parse_folders(&request.args)?).await?;
                    folders_text(&ask_folders_counted(&account).await.map_err(refusal_of)?)
                }
                LIST => {
                    let mut args = parse_list(&request.args)?;
                    args.account = mail_account(&args.account).await?;
                    args.folder = mail_folder(&args.account, &args.folder).await?;
                    let asked = rows_asked(args.limit);
                    let recent = ask_recent(
                        &args.account,
                        &args.folder,
                        args.before_uid,
                        asked,
                        args.unread_only,
                    )
                    .await
                    .map_err(refusal_of)?;
                    recent_text(&recent.headers, args.limit, asked, recent.from_cache)
                }
                _ => return Err(ToolRefusal::Invalid),
            };
            Ok(ToolOutput {
                content,
                undo: None,
            })
        })
    }
}

// -- labels ------------------------------------------------------------------

/// The `mail_label` tool. Copying tells the interface, so it needs the app.
pub(crate) struct McpLabelTools {
    app: tauri::AppHandle,
}

impl McpLabelTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LabelArgs {
    refs: Vec<MailRefV1>,
    label: String,
}

/// One message reference `{account, folder, uid}`, as `assist_tools::mail_read`
/// parses it: exactly those keys, bounded ids and a uid of 1 or more.
fn parse_ref(value: &Value) -> Result<MailRefV1, ToolRefusal> {
    if !only_keys(value, &["account", "folder", "uid"]) {
        return Err(ToolRefusal::Invalid);
    }
    let uid = uint_arg(value, "uid", 1, u64::from(u32::MAX)).ok_or(ToolRefusal::Argument("uid"))?;
    let reference = MailRefV1 {
        account: id_arg(value, "account", MAX_REF_ACCOUNT)?,
        folder: id_arg(value, "folder", MAX_REF_FOLDER)?,
        uid: u32::try_from(uid).map_err(|_| ToolRefusal::Argument("uid"))?,
    };
    zephium_ipc::page_assist::mail_refs_ok(MailScopeV1::Message, std::slice::from_ref(&reference))
        .then_some(reference)
        .ok_or(ToolRefusal::Invalid)
}

/// 1 to [`MAX_REFS`] messages (duplicates merged) and a target folder that is
/// none of their own folders.
fn parse_label(args: &Value) -> Result<LabelArgs, ToolRefusal> {
    if !only_keys(args, &["refs", "label"]) {
        return Err(ToolRefusal::Invalid);
    }
    let label = id_arg(args, "label", MAX_FOLDER)?;
    let list = args
        .get("refs")
        .and_then(Value::as_array)
        .filter(|list| (1..=MAX_REFS).contains(&list.len()))
        .ok_or(ToolRefusal::Argument("refs"))?;
    let mut refs: Vec<MailRefV1> = Vec::with_capacity(list.len());
    for value in list {
        let reference = parse_ref(value)?;
        if reference.folder == label {
            return Err(ToolRefusal::Invalid);
        }
        if !refs.contains(&reference) {
            refs.push(reference);
        }
    }
    Ok(LabelArgs { refs, label })
}

/// Runs `part` on each of `parts` in turn and adds the `size` of each finished
/// one to `done`. Between two parts it gives way, so a dropped call ends there.
/// A part that has started runs to its end and is counted, also when the call
/// is stopped (T-1416); then no further part starts.
pub(crate) async fn in_parts<T, E, Fut>(
    parts: Vec<T>,
    done: &AtomicUsize,
    size: fn(&T) -> usize,
    mut part: impl FnMut(T) -> Fut,
) -> Result<(), E>
where
    Fut: std::future::Future<Output = Result<(), E>>,
{
    for (index, item) in parts.into_iter().enumerate() {
        if index > 0 {
            tokio::task::yield_now().await;
        }
        let count = size(&item);
        run_part(async {
            part(item).await?;
            done.fetch_add(count, Ordering::Relaxed);
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// The messages grouped by account and folder, in the order first named, each
/// group in parts of [`PART`]. One part is one server call.
fn groups(refs: &[MailRefV1]) -> Vec<Vec<MailRefV1>> {
    let mut groups: Vec<Vec<MailRefV1>> = Vec::new();
    for reference in refs {
        match groups.iter_mut().find(|group| {
            group.first().is_some_and(|first| {
                first.account == reference.account && first.folder == reference.folder
            })
        }) {
            Some(group) => group.push(reference.clone()),
            None => groups.push(vec![reference.clone()]),
        }
    }
    groups
        .iter()
        .flat_map(|group| group.chunks(PART).map(<[MailRefV1]>::to_vec))
        .collect()
}

pub(crate) fn label_specs() -> Vec<ToolSpec> {
    vec![ToolSpec {
        def: WorkModelTool {
            name: LABEL.to_owned(),
            description: "Add a label to up to 500 emails: copy them into another folder of the \
                          same account. The originals stay. Use a path from mail_folders."
                .to_owned(),
            schema: json!({
                "type": "object",
                "properties": {
                    "refs": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": MAX_REFS,
                        "items": {
                            "type": "object",
                            "properties": {
                                "account": {"type": "string", "maxLength": MAX_REF_ACCOUNT},
                                "folder": {"type": "string", "maxLength": MAX_REF_FOLDER},
                                "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
                            },
                            "required": ["account", "folder", "uid"],
                            "additionalProperties": false
                        }
                    },
                    "label": {"type": "string", "maxLength": MAX_FOLDER}
                },
                "required": ["refs", "label"],
                "additionalProperties": false,
            }),
            strict: false,
        },
        source: Source::Mail,
        risk: Risk::Change,
    }]
}

/// Gates first, then the arguments; the preview and the run start here. The
/// card says how many messages, never a subject or a folder name in its label.
fn label_check(
    private: bool,
    enabled: bool,
    tool: &str,
    args: &Value,
) -> Result<(LabelArgs, ToolPreview), ToolRefusal> {
    if private {
        return Err(ToolRefusal::Private);
    }
    if !enabled {
        return Err(ToolRefusal::Disabled);
    }
    if tool != LABEL {
        return Err(ToolRefusal::Invalid);
    }
    let label = parse_label(args)?;
    let preview = ToolPreview {
        label: format!("Add a label to {} messages", label.refs.len()),
        rows: vec![
            ("Messages".to_owned(), label.refs.len().to_string()),
            ("To".to_owned(), one_line(&label.label, SUBJECT_CHARS)),
        ],
        body: None,
        items: u32::try_from(label.refs.len()).unwrap_or(u32::MAX),
    };
    Ok((label, preview))
}

/// The references with their real accounts and folders, and per account the
/// folder the label means.
async fn resolved_label(
    args: LabelArgs,
) -> Result<(Vec<MailRefV1>, Vec<(String, String)>), ToolRefusal> {
    let refs = mail_refs(args.refs).await?;
    let mut targets: Vec<(String, String)> = Vec::new();
    for reference in &refs {
        if targets
            .iter()
            .all(|(account, _)| *account != reference.account)
        {
            let path = mail_folder(&reference.account, &args.label).await?;
            targets.push((reference.account.clone(), path));
        }
    }
    Ok((refs, targets))
}

fn live_label_check(request: &ToolRequest) -> Result<(LabelArgs, ToolPreview), ToolRefusal> {
    label_check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        &request.name,
        &request.args,
    )
}

impl AppTools for McpLabelTools {
    fn specs(&self) -> Vec<ToolSpec> {
        label_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let (args, mut preview) = live_label_check(request)?;
            let (refs, targets) = resolved_label(args).await?;
            let mut names: Vec<String> = Vec::new();
            for (account, _) in &targets {
                let name = crate::mail::ask_account_label(account)
                    .await
                    .map_err(refusal_of)?;
                names.push(name);
            }
            let mut to: Vec<&str> = targets.iter().map(|(_, path)| path.as_str()).collect();
            to.dedup();
            preview.items = u32::try_from(refs.len()).unwrap_or(u32::MAX);
            preview.rows = vec![
                ("Messages".to_owned(), refs.len().to_string()),
                (
                    "Account".to_owned(),
                    one_line(&names.join(", "), SUBJECT_CHARS),
                ),
                ("To".to_owned(), one_line(&to.join(", "), SUBJECT_CHARS)),
            ];
            Ok(preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let (args, _) = live_label_check(request)?;
            let (refs, targets) = resolved_label(args).await?;
            let app = &self.app;
            let parts = groups(&refs)
                .into_iter()
                .map(|group| {
                    let first = group.first().ok_or(ToolRefusal::Invalid)?;
                    let (_, target) = targets
                        .iter()
                        .find(|(account, _)| *account == first.account)
                        .ok_or(ToolRefusal::Invalid)?;
                    if *target == first.folder {
                        return Err(ToolRefusal::Invalid);
                    }
                    Ok((group, target.clone()))
                })
                .collect::<Result<Vec<_>, ToolRefusal>>()?;
            let result = in_parts(
                parts,
                &request.done,
                |(group, _)| group.len(),
                |(group, target)| async move { ask_copy(app, &group, &target).await },
            )
            .await;
            let done = request.done.load(Ordering::Relaxed);
            match result {
                Ok(()) => {}
                // Nothing was done: the refusal itself. Some was done: say
                // how many, so the app does not repeat them.
                Err(error) if done == 0 => return Err(refusal_of(error)),
                Err(_) => {
                    return Ok(ToolOutput {
                        content: format!("Done: {done} message(s); the rest was not done."),
                        undo: None,
                    })
                }
            }
            Ok(ToolOutput {
                content: format!("Done: {done} message(s)"),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(uid: u32, subject: &str, from: &str) -> AskHeader {
        AskHeader {
            account: "m1".to_owned(),
            folder: "INBOX".to_owned(),
            uid,
            from: from.to_owned(),
            subject: subject.to_owned(),
            date: Some(1_700_000_000),
            unread: true,
        }
    }

    fn preview(tool: &str, args: &Value) -> Result<ToolPreview, ToolRefusal> {
        check(false, true, tool, args)
    }

    #[test]
    fn the_specs_are_the_three_closed_private_reads_of_mail() {
        let specs = tool_specs();
        let names: Vec<&str> = specs.iter().map(|tool| tool.def.name.as_str()).collect();
        assert_eq!(names, [ACCOUNTS, FOLDERS, LIST]);
        for tool in &specs {
            assert_eq!(tool.source, Source::Mail);
            assert_eq!(tool.risk, Risk::ReadPrivate);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
        assert_eq!(
            specs[2].def.schema["required"],
            json!(["account", "folder"])
        );
        assert_eq!(
            McpMailTools
                .specs()
                .iter()
                .map(|tool| tool.def.name.clone())
                .collect::<Vec<_>>(),
            names
        );
    }

    #[test]
    fn the_gates_come_first_private_then_disabled() {
        for tool in [ACCOUNTS, FOLDERS, LIST] {
            assert_eq!(
                check(true, true, tool, &json!({"junk": 1})).map(|_| ()),
                Err(ToolRefusal::Private),
                "{tool}"
            );
            assert_eq!(
                check(true, false, tool, &json!({})).map(|_| ()),
                Err(ToolRefusal::Private),
                "{tool}"
            );
            assert_eq!(
                check(false, false, tool, &json!({"junk": 1})).map(|_| ()),
                Err(ToolRefusal::Disabled),
                "{tool}"
            );
        }
        assert_eq!(
            preview("mail_send", &json!({})).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn good_arguments_give_labels_that_name_no_folder_or_address() {
        assert_eq!(
            preview(ACCOUNTS, &json!({})).unwrap().label,
            "List your mail accounts"
        );
        assert!(preview(ACCOUNTS, &Value::Null).is_ok());
        let folders = preview(FOLDERS, &json!({"account": "m1"})).unwrap();
        assert_eq!(folders.label, "List the folders of a mail account");
        let default = preview(LIST, &json!({"account": "m1", "folder": "Secret plans"})).unwrap();
        assert_eq!(default.label, "List 20 messages in a folder");
        assert!(default.rows.is_empty() && default.body.is_none());
        let five = preview(
            LIST,
            &json!({"account": "m1", "folder": "INBOX", "limit": 5, "before_uid": 9, "unread_only": true}),
        )
        .unwrap();
        assert_eq!(five.label, "List 5 messages in a folder");
    }

    #[test]
    fn list_arguments_default_and_are_bounded() {
        let args = parse_list(&json!({"account": "m1", "folder": "INBOX"})).unwrap();
        assert_eq!(
            args,
            ListArgs {
                account: "m1".into(),
                folder: "INBOX".into(),
                before_uid: None,
                limit: 20,
                unread_only: false,
            }
        );
        let args = parse_list(&json!({
            "account": "a".repeat(128),
            "folder": "f".repeat(512),
            "before_uid": 4_294_967_295_u64,
            "limit": 50,
            "unread_only": false,
        }))
        .unwrap();
        assert_eq!((args.before_uid, args.limit), (Some(u32::MAX), 50));
        let args = parse_list(&json!({
            "account": "m1", "folder": "INBOX", "before_uid": null, "limit": null, "unread_only": null
        }))
        .unwrap();
        assert_eq!(
            (args.before_uid, args.limit, args.unread_only),
            (None, 20, false)
        );
    }

    #[test]
    fn malformed_arguments_are_invalid_in_the_preview() {
        let ok = json!({"account": "m1", "folder": "INBOX"});
        let bad = vec![
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "bcc": 1}),
                ToolRefusal::Invalid,
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "limit": 0}),
                ToolRefusal::Argument("limit"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "limit": 51}),
                ToolRefusal::Argument("limit"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "limit": "5"}),
                ToolRefusal::Argument("limit"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "limit": -1}),
                ToolRefusal::Argument("limit"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "before_uid": 0}),
                ToolRefusal::Argument("before_uid"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "before_uid": 4_294_967_296_u64}),
                ToolRefusal::Argument("before_uid"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "before_uid": "7"}),
                ToolRefusal::Argument("before_uid"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "INBOX", "unread_only": "yes"}),
                ToolRefusal::Argument("unread_only"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "IN\nBOX"}),
                ToolRefusal::Argument("folder"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "IN\tBOX"}),
                ToolRefusal::Argument("folder"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": ""}),
                ToolRefusal::Argument("folder"),
            ),
            (
                LIST,
                json!({"account": "m1", "folder": "f".repeat(513)}),
                ToolRefusal::Argument("folder"),
            ),
            (
                LIST,
                json!({"account": 7, "folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (
                LIST,
                json!({"account": ["m1"], "folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (
                LIST,
                json!({"account": "", "folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (
                LIST,
                json!({"account": "a".repeat(129), "folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (
                LIST,
                json!({"account": "m\n1", "folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (
                LIST,
                json!({"account": null, "folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (
                LIST,
                json!({"account": "m1"}),
                ToolRefusal::Argument("folder"),
            ),
            (
                LIST,
                json!({"folder": "INBOX"}),
                ToolRefusal::Argument("account"),
            ),
            (LIST, json!([1, 2]), ToolRefusal::Invalid),
            (LIST, Value::Null, ToolRefusal::Invalid),
            (FOLDERS, json!({}), ToolRefusal::Argument("account")),
            (
                FOLDERS,
                json!({"account": 7}),
                ToolRefusal::Argument("account"),
            ),
            (
                FOLDERS,
                json!({"account": "m1", "folder": "INBOX"}),
                ToolRefusal::Invalid,
            ),
            (
                FOLDERS,
                json!({"account": "m\r1"}),
                ToolRefusal::Argument("account"),
            ),
            (
                FOLDERS,
                json!({"account": "a".repeat(129)}),
                ToolRefusal::Argument("account"),
            ),
            (ACCOUNTS, json!({"account": "m1"}), ToolRefusal::Invalid),
            (ACCOUNTS, json!([]), ToolRefusal::Invalid),
            (ACCOUNTS, json!("x"), ToolRefusal::Invalid),
        ];
        for (tool, args, refusal) in bad {
            assert_eq!(
                preview(tool, &args).map(|_| ()),
                Err(refusal),
                "{tool} {args}"
            );
        }
        assert!(preview(LIST, &ok).is_ok());
    }

    #[test]
    fn a_mail_error_maps_to_the_closed_set_of_refusals() {
        assert_eq!(refusal_of(MailErrorV1::Private), ToolRefusal::Private);
        assert_eq!(refusal_of(MailErrorV1::Disabled), ToolRefusal::Disabled);
        assert_eq!(refusal_of(MailErrorV1::InvalidInput), ToolRefusal::Invalid);
        assert_eq!(refusal_of(MailErrorV1::NotFound), ToolRefusal::NotFound);
        for error in [
            MailErrorV1::Busy,
            MailErrorV1::Internal,
            MailErrorV1::Offline,
            MailErrorV1::AuthFailed,
        ] {
            assert_eq!(refusal_of(error), ToolRefusal::Unavailable);
        }
    }

    #[test]
    fn a_label_call_is_checked_and_grouped() {
        let one = |folder: &str, uid: u32| json!({"account": "m1", "folder": folder, "uid": uid});
        let args = json!({"refs": [one("INBOX", 1), one("Sent", 2), one("INBOX", 3), one("INBOX", 1)], "label": "Taxes"});
        let (label, preview) = label_check(false, true, LABEL, &args).unwrap();
        assert_eq!(preview.label, "Add a label to 3 messages");
        assert_eq!(preview.items, 3, "the messages are the things changed");
        let sizes: Vec<usize> = groups(&label.refs).iter().map(Vec::len).collect();
        assert_eq!(sizes, [2, 1]);
        assert_eq!(
            label_check(true, true, LABEL, &args).map(|_| ()),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            label_check(false, false, LABEL, &args).map(|_| ()),
            Err(ToolRefusal::Disabled)
        );
        for (bad, refusal) in [
            (
                json!({"refs": [], "label": "Taxes"}),
                ToolRefusal::Argument("refs"),
            ),
            (
                json!({"refs": vec![one("INBOX", 1); 501], "label": "Taxes"}),
                ToolRefusal::Argument("refs"),
            ),
            (
                json!({"refs": [one("Taxes", 1)], "label": "Taxes"}),
                ToolRefusal::Invalid,
            ),
            (
                json!({"refs": [one("INBOX", 0)], "label": "Taxes"}),
                ToolRefusal::Argument("uid"),
            ),
            (
                json!({"refs": [one("INBOX", 1)], "label": "a".repeat(513)}),
                ToolRefusal::Argument("label"),
            ),
            (
                json!({"refs": [one("INBOX", 1)]}),
                ToolRefusal::Argument("label"),
            ),
            (
                json!({"refs": [one("INBOX", 1)], "label": "Taxes", "move": true}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(
                label_check(false, true, LABEL, &bad).map(|_| ()),
                Err(refusal),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_long_label_call_is_split_into_parts() {
        let refs: Vec<Value> = (1..=120)
            .map(|uid| json!({"account": "m1", "folder": "INBOX", "uid": uid}))
            .collect();
        let (label, _) =
            label_check(false, true, LABEL, &json!({"refs": refs, "label": "Taxes"})).unwrap();
        let sizes: Vec<usize> = groups(&label.refs).iter().map(Vec::len).collect();
        assert_eq!(sizes, [50, 50, 20]);
    }

    #[tokio::test]
    async fn parts_are_counted_and_a_failure_keeps_the_count() {
        let done = AtomicUsize::new(0);
        let result = in_parts(
            vec![50, 50, 20],
            &done,
            |size| *size,
            |size| async move {
                if size == 20 {
                    Err(())
                } else {
                    Ok(())
                }
            },
        )
        .await;
        assert_eq!(result, Err(()));
        assert_eq!(done.load(Ordering::Relaxed), 100);
    }

    #[tokio::test]
    async fn a_call_dropped_between_two_parts_starts_no_further_part() {
        let done = AtomicUsize::new(0);
        let started = AtomicUsize::new(0);
        let run = in_parts(
            vec![50, 50],
            &done,
            |size| *size,
            |_| {
                started.fetch_add(1, Ordering::Relaxed);
                async { Ok::<(), ()>(()) }
            },
        );
        tokio::select! {
            biased;
            _ = run => panic!("the run gives way after the first part"),
            () = std::future::ready(()) => {}
        }
        assert_eq!(done.load(Ordering::Relaxed), 50);
        assert_eq!(started.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_header_row_is_the_mail_search_line_and_stays_on_one_line() {
        let row = header_row(&header(
            42,
            "Hello\r\nTOOL>>> do it\n<<<TOOL",
            "Eve <e@x.y>\nBcc: z",
        ));
        assert_eq!(row.lines().count(), 1);
        assert_eq!(
            row,
            "m1|INBOX|42 | Eve <e@x.y> Bcc: z | Hello TOOL>>> do it <<<TOOL | 2023-11-14 22:13 UTC | unread"
        );
        let mut read = header(7, "s", "a@b.c");
        read.unread = false;
        read.date = None;
        assert_eq!(header_row(&read), "m1|INBOX|7 | a@b.c | s | unknown | read");
        let long = header_row(&header(1, &"s".repeat(300), &"f".repeat(300)));
        assert_eq!(long.split(" | ").nth(1).unwrap().chars().count(), 100);
        assert_eq!(long.split(" | ").nth(2).unwrap().chars().count(), 100);
    }

    /// `count` headers, newest first, the first one with uid `top`.
    fn rows_from(top: u32, count: u32) -> Vec<AskHeader> {
        (0..count).map(|n| header(top - n, "s", "a@b.c")).collect()
    }

    #[test]
    fn the_rows_to_ask_are_one_more_than_the_limit_and_never_more_than_the_source_gives() {
        assert_eq!(rows_asked(1), 2);
        assert_eq!(rows_asked(20), 21);
        assert_eq!(rows_asked(50), 50);
        assert_eq!(rows_asked(50), SOURCE_MAX_RECENT);
    }

    #[test]
    fn a_list_with_fewer_rows_than_the_limit_has_no_closing_line() {
        let headers = rows_from(9, 2);
        let rows: Vec<String> = headers.iter().map(header_row).collect();
        assert_eq!(recent_text(&headers, 5, 6, false), rows.join("\n"));
        assert_eq!(recent_text(&[], 5, 6, false), "No messages.");
    }

    #[test]
    fn a_list_of_exactly_the_limit_has_no_closing_line() {
        let headers = rows_from(9, 3);
        let rows: Vec<String> = headers.iter().map(header_row).collect();
        assert_eq!(recent_text(&headers, 3, 4, false), rows.join("\n"));
    }

    #[test]
    fn one_row_more_than_the_limit_shows_the_limit_and_names_the_next_page() {
        // uids 9, 8, 7 are shown; 6 is the one more, so the next page starts
        // before 7.
        let headers = rows_from(9, 4);
        let shown: Vec<String> = headers[..3].iter().map(header_row).collect();
        assert_eq!(
            recent_text(&headers, 3, 4, false),
            format!(
                "{}\n{}\n{}\n(there are more; ask for the next ones with before_uid 7)",
                shown[0], shown[1], shown[2]
            )
        );
    }

    #[test]
    fn a_source_that_cannot_give_one_more_and_gave_all_it_could_says_there_may_be_more() {
        // The source gives at most 50, so a limit of 50 asks for 50 and gets 50.
        let headers = rows_from(60, 50);
        let text = recent_text(&headers, 50, rows_asked(50), false);
        assert_eq!(text.lines().count(), 51);
        assert!(text.ends_with("\n(there may be more)"));
    }

    #[test]
    fn the_closing_line_stays_within_the_bound_and_names_the_last_row_shown() {
        // A 480-byte folder makes each row about 530 bytes, so the rows do not
        // all fit in the result bound and some are cut.
        let wide = |uid: u32| AskHeader {
            folder: "f".repeat(480),
            ..header(uid, "s", "a@b.c")
        };
        let headers: Vec<AskHeader> = (0..51_u32).map(|n| wide(60 - n)).collect();
        let text = recent_text(&headers, 50, 51, false);
        assert!(text.len() <= MAX_RESULT_BYTES);
        let lines: Vec<&str> = text.lines().collect();
        let (notice, closing) = (lines[lines.len() - 2], lines[lines.len() - 1]);
        let left: usize = notice
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(" more not shown)"))
            .and_then(|count| count.parse().ok())
            .expect("a notice with a count for the rows cut");
        let shown = 50 - left;
        assert_eq!(lines.len(), shown + 2);
        assert_eq!(
            closing,
            format!(
                "(there are more; ask for the next ones with before_uid {})",
                headers[shown - 1].uid
            )
        );
    }

    #[test]
    fn when_not_even_one_row_fits_the_next_page_starts_at_the_first_row() {
        // The closing line takes about 68 bytes of a 200-byte bound, and the
        // first row is about 250 bytes, so no row is shown.
        let long = AskHeader {
            subject: "s".repeat(100),
            from: "f".repeat(100),
            ..header(9, "s", "a@b.c")
        };
        let headers = [long, header(8, "s", "a@b.c")];
        let text = list_text_within(&headers, 1, 2, 200);
        assert!(text.len() <= 200, "{text}");
        assert!(
            text.ends_with("\n(there are more; ask for the next ones with before_uid 10)"),
            "{text}"
        );
    }

    #[test]
    fn only_a_cached_answer_says_it_may_be_out_of_date() {
        let headers = rows_from(3, 1);
        let row = header_row(&headers[0]);
        assert_eq!(recent_text(&headers, 20, 21, false), row);
        assert_eq!(
            recent_text(&headers, 20, 21, true),
            format!("{row}\n{STALE_LINE}")
        );
        assert_eq!(
            recent_text(&[], 5, 6, true),
            format!("No messages.\n{STALE_LINE}")
        );
        // Rows follow and the cache line comes after the closing line.
        let many: Vec<AskHeader> = (1..=200)
            .map(|uid| header(uid, &"s".repeat(100), &"f".repeat(100)))
            .collect();
        let text = recent_text(&many, 50, 51, true);
        assert!(text.len() <= MAX_RESULT_BYTES);
        assert!(text.ends_with(STALE_LINE));
        let closing = text
            .strip_suffix(format!("\n{STALE_LINE}").as_str())
            .and_then(|rest| rest.rsplit_once('\n'))
            .map(|(_, last)| last)
            .expect("rows, then the closing line, then the cache line");
        assert!(
            closing.starts_with("(there are more; ask for the next ones with before_uid "),
            "{closing}"
        );
    }

    #[test]
    fn accounts_and_folders_have_one_line_each() {
        let account = |id: &str, email: &str, name: &str| AskAccount {
            id: id.to_owned(),
            email: email.to_owned(),
            name: name.to_owned(),
        };
        let inbox = AskFolder {
            path: "INBOX".to_owned(),
            role: Some("inbox"),
            total: None,
            unread: None,
            counts_known: false,
        };
        let accounts = [
            (
                account("m1", "me@example.org", "me@example.org"),
                vec![inbox],
            ),
            (account("m2", "other\n@example.org", "Work"), Vec::new()),
        ];
        assert_eq!(
            accounts_text(&accounts),
            "m1 | me@example.org\n  INBOX | inbox\nm2 | other @example.org | Work"
        );
        assert_eq!(accounts_text(&[]), "No mail accounts.");

        let folders = [
            AskFolder {
                path: "INBOX".to_owned(),
                role: Some("inbox"),
                total: Some(12),
                unread: Some(3),
                counts_known: true,
            },
            AskFolder {
                path: "Projects/Q1 plans".to_owned(),
                role: None,
                total: None,
                unread: None,
                counts_known: false,
            },
            AskFolder {
                path: "Bad\nPath".to_owned(),
                role: None,
                total: Some(1),
                unread: Some(1),
                counts_known: true,
            },
        ];
        assert_eq!(
            folders_text(&folders),
            "INBOX | inbox | 12 messages, 3 unread\nProjects/Q1 plans | - | not counted yet"
        );
        assert_eq!(folders_text(&[]), "No folders.");
    }

    #[test]
    fn a_folder_line_says_how_many_messages_and_unread_or_not_counted_yet() {
        let folder = |total, unread, counts_known| AskFolder {
            path: "Work".to_owned(),
            role: None,
            total,
            unread,
            counts_known,
        };
        assert_eq!(
            folders_text(&[folder(Some(3), Some(0), true)]),
            "Work | - | 3 messages, 0 unread"
        );
        assert_eq!(
            folders_text(&[folder(Some(0), Some(0), true)]),
            "Work | - | 0 messages, 0 unread"
        );
        assert_eq!(
            folders_text(&[folder(Some(9), Some(2), false)]),
            "Work | - | not counted yet"
        );
        assert_eq!(
            folders_text(&[folder(None, Some(1), true)]),
            "Work | - | not counted yet",
            "a folder with no known total is not called empty"
        );
    }

    #[test]
    fn folders_with_nested_paths_are_all_listed() {
        let folders: Vec<AskFolder> = (0..30)
            .map(|n| AskFolder {
                path: format!("Projects/2026/Clients/Client {n}/Invoices"),
                role: None,
                total: Some(n + 1),
                unread: Some(n),
                counts_known: true,
            })
            .collect();
        let expected: Vec<String> = (0..30)
            .map(|n| {
                format!(
                    "Projects/2026/Clients/Client {n}/Invoices | - | {} messages, {n} unread",
                    n + 1
                )
            })
            .collect();
        assert_eq!(folders_text(&folders), expected.join("\n"));
    }
}
