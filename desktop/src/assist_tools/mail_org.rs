//! Mail organizing for Ask Zephium (T-584): `mail_mark_read`, `mail_flag`,
//! `mail_move`, `mail_archive`, `mail_trash` and `mail_delete` (T-1406), and
//! `mail_junk`, `mail_not_junk`, `mail_restore` and `mail_copy` (T-1349), up to
//! 500 messages per call (`mail_delete`: 50), in parts (T-1345). Only `mail_delete`
//! cannot be undone (the others note what each part changed, T-1346; `mail_copy`
//! leaves the originals, so it has nothing to undo): it is
//! `Destructive`, so the person is always asked, and it removes only messages
//! that are already in Trash (or of an account without a Trash folder). Trash
//! moves to the account's Trash folder and refuses when there is none, Archive
//! needs an Archive folder, and no request carries a "permanent" flag.
//! For many emails `mail_mark_read`, `mail_flag`, `mail_move`, `mail_archive`,
//! `mail_trash` and `mail_junk` take `match` instead of `refs` (T-1602): Zephium
//! finds the emails for the card, and the run changes exactly those, without
//! the ones that have gone. Such a call always asks (`permission::decide_call`).
//! The Mail gates (private window, `mail.enabled`) come first, in the preview
//! and in the run (`docs/fork-mail-ai.md`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use serde_json::{json, Value};
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, opt_str_arg, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{
    add_mail_change, MailChange, MailChanges, MailFlags, MovedMail,
};

use super::common::{
    join_bounded, mail_account, mail_folder_list, mail_refs, one_line, pick_folder, several, spec,
    Miss,
};
use super::mail_read::{id_text_ok, mail_gate, parse_refs, refs_schema, refusal_of};
use crate::mail::ask_tools::{
    ask_accounts, ask_copy, ask_flag_state, ask_folders, ask_match, AskMatched,
};
use crate::mail::AskOrg;
use crate::mcp_server::tools::mail::{in_parts, PART};

const MARK_READ: &str = "mail_mark_read";
const FLAG: &str = "mail_flag";
const MOVE: &str = "mail_move";
const ARCHIVE: &str = "mail_archive";
const TRASH: &str = "mail_trash";
const DELETE: &str = "mail_delete";
const JUNK: &str = "mail_junk";
const NOT_JUNK: &str = "mail_not_junk";
const RESTORE: &str = "mail_restore";
const COPY: &str = "mail_copy";
/// The answer when a message to delete for good is not in Trash yet.
const NOT_IN_TRASH: &str = "Only mail in Trash can be deleted for good, so nothing was deleted. Move it with mail_trash first, then list the Trash folder.";
/// The answers when the account has no folder to put spam in or to archive to.
const NO_JUNK_FOLDER: &str = "This account has no spam (Junk) folder, so these messages were not marked as spam. They can be moved to another folder or to Trash instead.";
const NO_ARCHIVE_FOLDER: &str = "This account has no Archive folder, so these messages were not archived. They can be moved to another folder instead.";
/// Most messages one call names.
const MAX_REFS: usize = 500;
/// Most messages one delete for good names.
const MAX_DELETE_REFS: usize = 50;
const MAX_FOLDER: usize = 256;
const MAX_ACCOUNT: usize = 64;
const MAX_QUERY: usize = 200;
/// Most senders the card of a `match` names.
const MAX_SENDERS: usize = 10;
const EITHER: &str = "Give either refs or match, not both.";
const TOO_WIDE: &str = "This match names no emails: give a query, a folder or unread_only true. An account alone is not enough.";
const NO_MATCH: &str =
    "No saved email that still needs this change matches, so nothing was changed.";
const LIST_LOST: &str =
    "The list of matching emails is no longer there, so nothing was changed. Call again.";
/// Most folder paths a "no such folder" answer lists.
const MAX_LISTED: usize = 60;
/// The start of the answer when a move names no folder of an account.
const NO_FOLDER: &str = "There is no folder with this name. Folders: ";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_sort",
        action: "mark_read",
        inner: "mail_mark_read",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "flag",
        inner: "mail_flag",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "move",
        inner: "mail_move",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "archive",
        inner: "mail_archive",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "trash",
        inner: "mail_trash",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "junk",
        inner: "mail_junk",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "not_junk",
        inner: "mail_not_junk",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "restore",
        inner: "mail_restore",
        outside: true,
    },
    Row {
        group: "mail_sort",
        action: "copy",
        inner: "mail_copy",
        outside: true,
    },
    Row {
        group: "mail_delete",
        action: "mail",
        inner: "mail_delete",
        outside: true,
    },
];

pub(crate) struct MailOrgTools {
    app: tauri::AppHandle,
}

impl MailOrgTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// What a checked call does to its messages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Action {
    /// A change of flags, of the place or a removal: `ask_organize` per part.
    Organize(AskOrg),
    /// A copy into this folder of each account: `ask_copy` per part.
    Copy(String),
}

/// The emails of a `match`, in the words of `mail_search`.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Search {
    query: Option<String>,
    account: Option<String>,
    folder: Option<String>,
    unread_only: bool,
}

/// A checked call: what to do and to which messages (duplicates merged), or
/// the search that finds them; then `refs` is empty.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Plan {
    action: Action,
    refs: Vec<MailRefV1>,
    matching: Option<Search>,
}

/// Whether `tool` takes `match`: never a delete for good.
fn takes_match(tool: &str) -> bool {
    [MARK_READ, FLAG, MOVE, ARCHIVE, TRASH, JUNK].contains(&tool)
}

/// The checked `match`. It must name emails: an account alone does not.
fn parse_match(value: &Value) -> Result<Search, ToolRefusal> {
    if !only_keys(value, &["query", "account", "folder", "unread_only"]) {
        return Err(ToolRefusal::Argument(
            "match: query, account, folder, unread_only",
        ));
    }
    let text = |key: &'static str, max: usize| match opt_str_arg(value, key, max) {
        Ok(Some(text)) if !id_text_ok(&text, max) => Err(ToolRefusal::Argument(key)),
        Ok(text) => Ok(text),
        Err(_) => Err(ToolRefusal::Argument(key)),
    };
    let unread_only = match value.get("unread_only") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(on)) => *on,
        Some(_) => return Err(ToolRefusal::Argument("unread_only")),
    };
    let search = Search {
        query: text("query", MAX_QUERY)?.filter(|query| !query.trim().is_empty()),
        account: text("account", MAX_ACCOUNT)?,
        folder: text("folder", MAX_FOLDER)?,
        unread_only,
    };
    if search.query.is_none() && search.folder.is_none() && !search.unread_only {
        return Err(ToolRefusal::Because(TOO_WIDE));
    }
    Ok(search)
}

fn flag_arg(args: &Value, key: &'static str) -> Result<bool, ToolRefusal> {
    args.get(key)
        .and_then(Value::as_bool)
        .ok_or(ToolRefusal::Argument(key))
}

/// The checked plan of `tool`, or why it is refused. No gate, no store.
fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        MARK_READ => &["refs", "match", "read"],
        FLAG => &["refs", "match", "flagged"],
        MOVE => &["refs", "match", "to_folder"],
        COPY => &["refs", "to_folder"],
        ARCHIVE | TRASH | JUNK => &["refs", "match"],
        DELETE | NOT_JUNK | RESTORE => &["refs"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    let action = match tool {
        MARK_READ => Action::Organize(AskOrg::MarkRead(flag_arg(args, "read")?)),
        FLAG => Action::Organize(AskOrg::Flag(flag_arg(args, "flagged")?)),
        MOVE | COPY => {
            let folder = str_arg(args, "to_folder", MAX_FOLDER)
                .filter(|folder| id_text_ok(folder, MAX_FOLDER))
                .ok_or(ToolRefusal::Argument("to_folder"))?;
            if tool == COPY {
                Action::Copy(folder)
            } else {
                Action::Organize(AskOrg::Move(folder))
            }
        }
        ARCHIVE => Action::Organize(AskOrg::Archive),
        DELETE => Action::Organize(AskOrg::DeleteForGood),
        JUNK => Action::Organize(AskOrg::Junk),
        NOT_JUNK => Action::Organize(AskOrg::NotJunk),
        RESTORE => Action::Organize(AskOrg::Restore),
        _ => Action::Organize(AskOrg::Trash),
    };
    let given = |key: &str| args.get(key).is_some_and(|value| !value.is_null());
    if takes_match(tool) && given("match") {
        if given("refs") {
            return Err(ToolRefusal::Because(EITHER));
        }
        return Ok(Plan {
            action,
            refs: Vec::new(),
            matching: Some(parse_match(&args["match"])?),
        });
    }
    let max = if tool == DELETE {
        MAX_DELETE_REFS
    } else {
        MAX_REFS
    };
    let refs = parse_refs(args, max)?;
    // A copy into the folder a message is in would copy it onto itself.
    let onto_itself = match &action {
        Action::Copy(folder) => refs.iter().any(|reference| reference.folder == *folder),
        Action::Organize(_) => false,
    };
    if onto_itself {
        return Err(ToolRefusal::Invalid);
    }
    Ok(Plan {
        action,
        refs,
        matching: None,
    })
}

// -- match (T-1602) ----------------------------------------------------------

/// The emails a `match` found, as the card shows them and the run changes them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Found {
    /// Newest first, at most [`MAX_REFS`].
    refs: Vec<MailRefV1>,
    /// How many more match.
    left: usize,
    /// The search itself stopped early, so `left` is the least there are.
    at_least: bool,
    /// Senders and dates of `refs`, for the card.
    rows: Vec<(String, String)>,
}

/// The folder `action` moves to in an account with these folders, if it has one.
fn place_of(action: &AskOrg, folders: &[(String, Option<&'static str>)]) -> Option<String> {
    let role = match action {
        AskOrg::Move(name) => return pick_folder(name, folders).ok(),
        AskOrg::Archive => "archive",
        AskOrg::Trash => "trash",
        AskOrg::Junk => "junk",
        _ => return None,
    };
    folders
        .iter()
        .find(|(_, has)| *has == Some(role))
        .map(|(path, _)| path.clone())
}

/// Whether the call would change this email at all. One that is already as
/// asked is left out, so a second call goes on with the next ones.
fn needs(action: &AskOrg, place: Option<&str>, email: &AskMatched) -> bool {
    match action {
        AskOrg::MarkRead(read) => email.header.unread == *read,
        AskOrg::Flag(flagged) => email.flagged != *flagged,
        _ => place != Some(email.header.folder.as_str()),
    }
}

/// `Anna <a@b.de> (12); Shop <s@c.de> (3); and 4 more senders`.
fn senders_text(emails: &[AskMatched]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for email in emails {
        let from = email.header.from.as_str();
        match counts.iter_mut().find(|(known, _)| *known == from) {
            Some((_, count)) => *count += 1,
            None => counts.push((from, 1)),
        }
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    let mut parts: Vec<String> = counts
        .iter()
        .take(MAX_SENDERS)
        .map(|(from, count)| format!("{} ({count})", one_line(from, 80)))
        .collect();
    if counts.len() > MAX_SENDERS {
        parts.push(format!("and {} more senders", counts.len() - MAX_SENDERS));
    }
    parts.join("; ")
}

fn day_text(seconds: i64) -> Option<String> {
    zephium_calendar::jiff::Timestamp::from_second(seconds)
        .ok()
        .map(|at| at.strftime("%Y-%m-%d").to_string())
}

/// The newest [`MAX_REFS`] of `emails`, and what the card says about them.
fn chosen(mut emails: Vec<AskMatched>, at_least: bool) -> Found {
    emails.sort_by_key(|email| std::cmp::Reverse(email.header.date));
    let left = emails.len().saturating_sub(MAX_REFS);
    emails.truncate(MAX_REFS);
    let mut rows = vec![("Senders".to_owned(), senders_text(&emails))];
    let dates = || emails.iter().filter_map(|email| email.header.date);
    for (label, date) in [("Newest", dates().max()), ("Oldest", dates().min())] {
        if let Some(day) = date.and_then(day_text) {
            rows.push((label.to_owned(), day));
        }
    }
    if left > 0 || at_least {
        let least = if at_least { "At least " } else { "" };
        rows.push((
            "Not included".to_owned(),
            format!("{least}{left} more; one step takes {MAX_REFS}"),
        ));
    }
    Found {
        refs: emails
            .into_iter()
            .map(|email| MailRefV1 {
                account: email.header.account,
                folder: email.header.folder,
                uid: email.header.uid,
            })
            .collect(),
        left,
        at_least,
        rows,
    }
}

/// Finds the emails of `search` that `action` would change. Without words and
/// folder it reads the Inbox, as the search does.
async fn find(search: &Search, action: &AskOrg) -> Result<Found, ToolRefusal> {
    let accounts = match &search.account {
        Some(named) => vec![mail_account(named).await?],
        None => ask_accounts()
            .await
            .map_err(refusal_of)?
            .into_iter()
            .map(|(id, _)| id)
            .collect(),
    };
    let (mut emails, mut at_least) = (Vec::new(), false);
    for account in accounts {
        let folders = mail_folder_list(&account).await?;
        let folder = match &search.folder {
            Some(named) => Some(match pick_folder(named, &folders) {
                Ok(path) => path,
                // As the search does: the saved list may be incomplete.
                Err(Miss::Nothing) => named.clone(),
                Err(Miss::Several(first, second)) => return Err(several(&first, &second)),
            }),
            None if search.query.is_some() => None,
            None => match folders.iter().find(|(_, role)| *role == Some("inbox")) {
                Some((path, _)) => Some(path.clone()),
                None => continue,
            },
        };
        let (found, more) = ask_match(
            search.query.as_deref(),
            &account,
            folder.as_deref(),
            search.unread_only,
        )
        .await
        .map_err(refusal_of)?;
        at_least |= more;
        let place = place_of(action, &folders);
        emails.extend(
            found
                .into_iter()
                .filter(|email| needs(action, place.as_deref(), email)),
        );
    }
    if emails.is_empty() {
        return Err(ToolRefusal::Because(NO_MATCH));
    }
    Ok(chosen(emails, at_least))
}

/// The lists shown on cards whose calls have not run yet. A call is known by
/// its `done` counter, which the preview and the run share.
static SHOWN: Mutex<Vec<(Weak<AtomicUsize>, Found)>> = Mutex::new(Vec::new());

/// Keeps `found` for the run of this call. Lists of calls that ended go.
fn keep(call: &Arc<AtomicUsize>, found: Found) {
    let call = Arc::downgrade(call);
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    shown.retain(|(other, _)| other.strong_count() > 0 && !other.ptr_eq(&call));
    shown.push((call, found));
}

/// The list the card of this call showed, once.
fn take(call: &Arc<AtomicUsize>) -> Option<Found> {
    let call = Arc::downgrade(call);
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let at = shown.iter().position(|(other, _)| other.ptr_eq(&call))?;
    Some(shown.swap_remove(at).1)
}

/// The uids of `part` that are still in their folder.
fn present(part: Vec<MailRefV1>, states: &[(u32, bool, bool)]) -> Vec<MailRefV1> {
    part.into_iter()
        .filter(|reference| states.iter().any(|(uid, _, _)| *uid == reference.uid))
        .collect()
}

/// `refs` without the emails that have gone since the card was shown.
async fn still_there(refs: &[MailRefV1]) -> Result<Vec<MailRefV1>, ToolRefusal> {
    let mut there = Vec::with_capacity(refs.len());
    for part in copy_parts(refs) {
        let states = ask_flag_state(&part).await.map_err(refusal_of)?;
        there.extend(present(part, &states));
    }
    Ok(there)
}

/// What follows the answer when more emails match than one call takes.
fn left_text(found: &Found) -> String {
    match (found.left, found.at_least) {
        (0, false) => String::new(),
        (left, false) => format!("\n{left} more email(s) match. Call again for them."),
        (left, true) => format!("\nAt least {left} more email(s) match. Call again for them."),
    }
}

/// The run of a `match`: the emails its card showed, never a new search.
async fn match_run(
    app: &tauri::AppHandle,
    action: &AskOrg,
    request: &ToolRequest,
) -> Result<ToolOutput, ToolRefusal> {
    let found = take(&request.done).ok_or(ToolRefusal::Because(LIST_LOST))?;
    let refs = still_there(&found.refs).await?;
    let mut output = organize_run(app, action, &refs, request).await?;
    output.content.push_str(&left_text(&found));
    Ok(output)
}

fn label(tool: &str) -> &'static str {
    match tool {
        MARK_READ => "Mark mail as read",
        FLAG => "Flag mail",
        MOVE => "Move mail",
        ARCHIVE => "Archive mail",
        DELETE => "Delete mail for good",
        JUNK => "Mark as junk",
        NOT_JUNK => "Not junk",
        RESTORE => "Restore from Trash",
        COPY => "Copy mail",
        _ => "Move mail to Trash",
    }
}

/// `Messages` = the count, and for a move or a copy `To` = the folder. Never a
/// subject. The count is also the number of things the call changes.
fn preview_of(tool: &str, plan: &Plan) -> ToolPreview {
    let mut rows = vec![("Messages".to_owned(), plan.refs.len().to_string())];
    if let Action::Organize(AskOrg::Move(folder)) | Action::Copy(folder) = &plan.action {
        rows.push(("To".to_owned(), one_line(folder, 100)));
    }
    ToolPreview {
        label: label(tool).to_owned(),
        rows,
        body: None,
        items: u32::try_from(plan.refs.len()).unwrap_or(u32::MAX),
    }
}

/// The messages grouped by account and folder, in the order first named, each
/// group in parts of [`PART`]. One part is one server call.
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
        .into_iter()
        .flat_map(|(account, folder, uids)| {
            uids.chunks(PART)
                .map(|part| (account.clone(), folder.clone(), part.to_vec()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The copy parts: [`groups`] as the references `ask_copy` takes, one account
/// and one folder each.
fn copy_parts(refs: &[MailRefV1]) -> Vec<Vec<MailRefV1>> {
    groups(refs)
        .into_iter()
        .map(|(account, folder, uids)| {
            uids.into_iter()
                .map(|uid| MailRefV1 {
                    account: account.clone(),
                    folder: folder.clone(),
                    uid,
                })
                .collect()
        })
        .collect()
}

/// The answer of a copy. The originals always stay; `rest_not_done` says that
/// a later part did not run.
fn copied_text(done: usize, rest_not_done: bool) -> String {
    if rest_not_done {
        format!("Done: {done} message(s) copied; the originals stay; the rest was not done.")
    } else {
        format!("Done: {done} message(s) copied; the originals stay.")
    }
}

/// The folders of one account as `(path, role)`.
type Folders = Vec<(String, Option<&'static str>)>;

/// Why a move or a copy has no folder in some account.
#[derive(Clone, Debug, Eq, PartialEq)]
enum NoTarget {
    /// Nothing fits: the folder paths of that account.
    Missing(Vec<String>),
    Several(String, String),
}

/// The folder of each account, in the order the accounts were named. `Err` is
/// for the first account without one such folder: then nothing is moved in any
/// account.
fn move_targets(
    name: &str,
    accounts: &[(String, Folders)],
) -> Result<Vec<(String, String)>, NoTarget> {
    accounts
        .iter()
        .map(|(account, folders)| match pick_folder(name, folders) {
            Ok(path) => Ok((account.clone(), path)),
            Err(Miss::Nothing) => Err(NoTarget::Missing(
                folders.iter().map(|(path, _)| path.clone()).collect(),
            )),
            Err(Miss::Several(first, second)) => Err(NoTarget::Several(first, second)),
        })
        .collect()
}

/// The folder a move puts one account's messages in.
fn target_of(targets: &[(String, String)], account: &str) -> Result<String, ToolRefusal> {
    targets
        .iter()
        .find(|(known, _)| known == account)
        .map(|(_, path)| path.clone())
        .ok_or(ToolRefusal::Invalid)
}

/// The answer when a move names no folder: up to [`MAX_LISTED`] folder paths,
/// one per line, so that the next call can name one of them.
fn no_folder_text(folders: &[String]) -> String {
    let lines: Vec<String> = folders
        .iter()
        .take(MAX_LISTED)
        .map(|path| one_line(path, MAX_FOLDER))
        .collect();
    format!("{NO_FOLDER}{}", join_bounded(&lines))
}

/// The folders of each account the groups name, each account asked once.
async fn folders_of_accounts(
    groups: &[(String, String, Vec<u32>)],
) -> Result<Vec<(String, Folders)>, ToolRefusal> {
    let mut accounts: Vec<(String, Folders)> = Vec::new();
    for (account, _, _) in groups {
        if accounts.iter().all(|(known, _)| known != account) {
            let folders = ask_folders(account).await.map_err(organize_refusal)?;
            accounts.push((
                account.clone(),
                folders
                    .into_iter()
                    .map(|folder| (folder.path, folder.role))
                    .collect(),
            ));
        }
    }
    Ok(accounts)
}

/// The card of a checked call with the real account and folders.
async fn resolved_preview(tool: &str, mut plan: Plan) -> Result<ToolPreview, ToolRefusal> {
    plan.refs = mail_refs(plan.refs).await?;
    let jobs = groups(&plan.refs);
    let mut names: Vec<String> = Vec::new();
    let mut from: Vec<String> = Vec::new();
    for (account, folder, _) in &jobs {
        let name = crate::mail::ask_account_label(account)
            .await
            .map_err(organize_refusal)?;
        if !names.contains(&name) {
            names.push(name);
        }
        if !from.contains(folder) {
            from.push(folder.clone());
        }
    }
    let to = match &plan.action {
        Action::Organize(AskOrg::Move(name)) | Action::Copy(name) => {
            match move_targets(name, &folders_of_accounts(&jobs).await?) {
                Ok(targets) => {
                    let mut paths: Vec<String> = Vec::new();
                    for (_, path) in targets {
                        if !paths.contains(&path) {
                            paths.push(path);
                        }
                    }
                    Some(paths.join(", "))
                }
                Err(NoTarget::Missing(_)) => Some("No folder has this name".to_owned()),
                Err(NoTarget::Several(first, second)) => return Err(several(&first, &second)),
            }
        }
        _ => None,
    };
    let mut preview = preview_of(tool, &plan);
    preview.rows.retain(|(label, _)| label != "To");
    preview
        .rows
        .push(("Account".to_owned(), one_line(&names.join(", "), 100)));
    preview
        .rows
        .push(("Folder".to_owned(), one_line(&from.join(", "), 100)));
    if let Some(to) = to {
        preview.rows.push(("To".to_owned(), one_line(&to, 100)));
    }
    Ok(preview)
}

fn done_text(done: usize) -> String {
    format!("Done: {done} message(s)")
}

/// [`in_parts`], noting what each finished part changed before the next runs.
async fn noted_parts<T, E, Fut>(
    parts: Vec<T>,
    done: &AtomicUsize,
    changed: &MailChanges,
    size: fn(&T) -> usize,
    mut part: impl FnMut(T) -> Fut,
) -> Result<(), E>
where
    Fut: std::future::Future<Output = Result<Option<MailChange>, E>>,
{
    in_parts(parts, done, size, |item| {
        let running = part(item);
        async move {
            if let Some(change) = running.await? {
                add_mail_change(changed, change);
            }
            Ok(())
        }
    })
    .await
}

/// The messages of one part whose mark the call changes, with the value before.
/// A message whose state is not known is left out.
async fn flags_before(
    account: &str,
    folder: &str,
    uids: &[u32],
    action: &AskOrg,
) -> Option<MailFlags> {
    let (flagged, target) = match action {
        AskOrg::MarkRead(on) => (false, *on),
        AskOrg::Flag(on) => (true, *on),
        _ => return None,
    };
    let mut changing = Vec::new();
    // One at a time: the lookup takes a bounded list.
    for &uid in uids {
        let reference = MailRefV1 {
            account: account.to_owned(),
            folder: folder.to_owned(),
            uid,
        };
        let found = crate::mail::ask_tools::ask_flag_state(std::slice::from_ref(&reference))
            .await
            .ok()?;
        if found
            .first()
            .is_some_and(|(_, seen, flag)| if flagged { *flag } else { *seen } != target)
        {
            changing.push(uid);
        }
    }
    (!changing.is_empty()).then(|| MailFlags {
        account: account.to_owned(),
        folder: folder.to_owned(),
        uids: changing,
        flagged,
        before: !target,
    })
}

/// The schema of `match`. A model sees this text through the group tool.
fn match_schema() -> Value {
    json!({
        "type": "object",
        "description": "For many emails use match, not refs: all that fit, in the words of mail_find search.",
        "properties": {
            "query": {"type": "string", "maxLength": MAX_QUERY},
            "account": {"type": "string", "maxLength": MAX_ACCOUNT},
            "folder": {"type": "string", "maxLength": MAX_FOLDER},
            "unread_only": {"type": "boolean"}
        },
        "required": [],
        "additionalProperties": false
    })
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let matching = match_schema();
    let refs = refs_schema(MAX_REFS);
    let delete_refs = refs_schema(MAX_DELETE_REFS);
    vec![
        spec(
            MARK_READ,
            "Mark up to 500 emails as read or unread. For many emails use match, not refs.",
            json!({"refs": refs.clone(), "match": matching.clone(), "read": {"type": "boolean"}}),
            &["read"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            FLAG,
            "Flag or unflag up to 500 emails. For many emails use match, not refs.",
            json!({"refs": refs.clone(), "match": matching.clone(), "flagged": {"type": "boolean"}}),
            &["flagged"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            MOVE,
            "Move up to 500 emails to another folder of the same account. For many emails use match, not refs.",
            json!({"refs": refs.clone(), "match": matching.clone(), "to_folder": {"type": "string", "maxLength": MAX_FOLDER}}),
            &["to_folder"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            ARCHIVE,
            "Move up to 500 emails to the account's Archive folder. For many emails use match, not refs.",
            json!({"refs": refs.clone(), "match": matching.clone()}),
            &[],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            TRASH,
            "Move up to 500 emails to the account's Trash folder. Nothing is deleted for good. For many emails use match, not refs.",
            json!({"refs": refs.clone(), "match": matching.clone()}),
            &[],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            DELETE,
            "Delete up to 50 emails in the Trash folder for good. This cannot be undone.",
            json!({"refs": delete_refs}),
            &["refs"],
            Source::Mail,
            Risk::Destructive,
        ),
        spec(
            JUNK,
            "Mark up to 500 emails as junk (spam): move them to the account's Junk folder. For many emails use match, not refs.",
            json!({"refs": refs.clone(), "match": matching.clone()}),
            &[],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            NOT_JUNK,
            "Move up to 500 emails from the Junk folder to the Inbox. Other mail is refused.",
            json!({"refs": refs.clone()}),
            &["refs"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            RESTORE,
            "Move up to 500 emails from the Trash folder back to the Inbox. Other mail is refused.",
            json!({"refs": refs.clone()}),
            &["refs"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            COPY,
            "Copy up to 500 emails into another folder of the same account. The originals stay. Use a path from mail_folders.",
            json!({"refs": refs.clone(), "to_folder": {"type": "string", "maxLength": MAX_FOLDER}}),
            &["refs", "to_folder"],
            Source::Mail,
            Risk::Change,
        ),
    ]
}

/// Gates first, then the arguments; shared by the preview and the run.
pub(super) fn check(
    private: bool,
    enabled: bool,
    tool: &str,
    args: &Value,
) -> Result<Plan, ToolRefusal> {
    mail_gate(private, enabled)?;
    plan(tool, args)
}

/// [`check`] on the live window roster and the `mail.enabled` setting.
fn live_check(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        tool,
        args,
    )
}

impl AppTools for MailOrgTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let mut plan = live_check(&request.name, &request.args)?;
            if let (Some(search), Action::Organize(action)) = (&plan.matching, &plan.action) {
                let found = find(search, action).await?;
                plan.refs.clone_from(&found.refs);
                let mut preview = resolved_preview(&request.name, plan).await?;
                preview.rows.extend(found.rows.iter().cloned());
                keep(&request.done, found);
                return Ok(preview);
            }
            resolved_preview(&request.name, plan).await
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let mut plan = live_check(&request.name, &request.args)?;
            if let (Some(_), Action::Organize(action)) = (&plan.matching, &plan.action) {
                return match_run(&self.app, action, request).await;
            }
            plan.refs = mail_refs(plan.refs).await?;
            match &plan.action {
                Action::Copy(folder) => copy_run(&self.app, &plan.refs, folder, request).await,
                Action::Organize(action) => {
                    organize_run(&self.app, action, &plan.refs, request).await
                }
            }
        })
    }
}

/// The answer when a move or a copy has no folder in some account.
fn no_target(why: NoTarget) -> Result<ToolOutput, ToolRefusal> {
    match why {
        NoTarget::Missing(listed) => Ok(ToolOutput {
            content: no_folder_text(&listed),
            undo: None,
        }),
        NoTarget::Several(first, second) => Err(several(&first, &second)),
    }
}

/// A copy: `ask_copy` per account and folder, in parts. The originals stay, so
/// the call has no undo.
async fn copy_run(
    app: &tauri::AppHandle,
    refs: &[MailRefV1],
    folder: &str,
    request: &ToolRequest,
) -> Result<ToolOutput, ToolRefusal> {
    // The folder is found in every account before anything is copied.
    let accounts = folders_of_accounts(&groups(refs)).await?;
    let targets = match move_targets(folder, &accounts) {
        Ok(targets) => targets,
        Err(why) => return no_target(why),
    };
    // A copy into the folder a message is in would copy it onto itself.
    let parts = copy_parts(refs)
        .into_iter()
        .map(|part| {
            let first = part.first().ok_or(ToolRefusal::Invalid)?;
            let target = target_of(&targets, &first.account)?;
            if target == first.folder {
                return Err(ToolRefusal::Invalid);
            }
            Ok((part, target))
        })
        .collect::<Result<Vec<_>, ToolRefusal>>()?;
    let result = in_parts(
        parts,
        &request.done,
        |(part, _)| part.len(),
        |(part, target)| async move { ask_copy(app, &part, &target).await },
    )
    .await;
    let done = request.done.load(Ordering::Relaxed);
    match result {
        Ok(()) => Ok(ToolOutput {
            content: copied_text(done, false),
            undo: None,
        }),
        // Nothing was done: the refusal itself. Some was done: say how many,
        // so the model does not repeat them.
        Err(error) if done == 0 => Err(refusal_of(error)),
        Err(_) => Ok(ToolOutput {
            content: copied_text(done, true),
            undo: None,
        }),
    }
}

/// An organize call. A move finds its folder in every account first, a delete
/// for good checks every folder first, and each part is noted for undo.
async fn organize_run(
    app: &tauri::AppHandle,
    action: &AskOrg,
    refs: &[MailRefV1],
    request: &ToolRequest,
) -> Result<ToolOutput, ToolRefusal> {
    let jobs = groups(refs);
    // A move finds its folder in every account before anything moves.
    let targets = match action {
        AskOrg::Move(name) => {
            let accounts = folders_of_accounts(&jobs).await?;
            match move_targets(name, &accounts) {
                Ok(targets) => targets,
                Err(why) => return no_target(why),
            }
        }
        _ => Vec::new(),
    };
    // Every folder is checked before anything is deleted.
    if *action == AskOrg::DeleteForGood {
        for (account, folder, _) in &jobs {
            if !crate::mail::ask_tools::ask_may_delete(account, folder)
                .await
                .map_err(organize_refusal)?
            {
                return Ok(ToolOutput {
                    content: NOT_IN_TRASH.to_owned(),
                    undo: None,
                });
            }
        }
    }
    // Every part knows its folder before the first one runs.
    let parts = jobs
        .into_iter()
        .map(|(account, folder, uids)| {
            let part_action = match action {
                AskOrg::Move(_) => AskOrg::Move(target_of(&targets, &account)?),
                other => other.clone(),
            };
            Ok((account, folder, uids, part_action))
        })
        .collect::<Result<Vec<_>, ToolRefusal>>()?;
    let result = noted_parts(
        parts,
        &request.done,
        &request.changed,
        |(_, _, uids, _)| uids.len(),
        |(account, folder, uids, part_action)| async move {
            let marked = flags_before(&account, &folder, &uids, &part_action).await;
            let moved =
                crate::mail::ask_organize(app, &account, &folder, &uids, &part_action).await?;
            let moved_any = moved.as_ref().is_some_and(|(_, places)| !places.is_empty());
            Ok(match moved {
                Some((to, places)) => Some(MailChange::Moved(MovedMail {
                    account,
                    from: folder,
                    to,
                    places,
                }))
                .filter(|_| moved_any),
                None => marked.map(MailChange::Flags),
            })
        },
    )
    .await;
    let done = request.done.load(Ordering::Relaxed);
    let content = match result {
        Ok(()) => done_text(done),
        Err(error) => failed_text(action, error, done)?,
    };
    Ok(ToolOutput {
        content,
        undo: None,
    })
}

/// The answer after a part failed. A missing spam or archive folder is said in
/// words. Nothing was done: else the refusal itself. Some was done: say how many,
/// so the model does not repeat them.
fn failed_text(
    action: &AskOrg,
    error: crate::mail::MailErrorV1,
    done: usize,
) -> Result<String, ToolRefusal> {
    let missing = match action {
        AskOrg::Junk => Some(NO_JUNK_FOLDER),
        AskOrg::Archive => Some(NO_ARCHIVE_FOLDER),
        _ => None,
    }
    .filter(|_| error == crate::mail::MailErrorV1::Unsupported);
    match (done, missing) {
        (0, Some(why)) => Err(ToolRefusal::Because(why)),
        (0, None) => Err(organize_refusal(error)),
        (_, Some(why)) => Ok(format!("{}; the rest was not done. {why}", done_text(done))),
        (_, None) => Ok(format!("{}; the rest was not done.", done_text(done))),
    }
}

/// The closed mapping of the Mail tools, except that a missing Trash or
/// Archive folder is "not available" rather than an invalid call.
fn organize_refusal(error: crate::mail::MailErrorV1) -> ToolRefusal {
    use crate::mail::MailErrorV1 as E;
    match error {
        E::NoTrash | E::Unsupported => ToolRefusal::Unavailable,
        other => refusal_of(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(uid: u32) -> Value {
        json!({"account": "m1", "folder": "INBOX", "uid": uid})
    }

    fn refs(count: u32) -> Value {
        Value::Array((1..=count).map(reference).collect())
    }

    #[test]
    fn one_to_five_hundred_references_are_accepted_and_zero_and_more_are_not() {
        for count in [1, 2, 500] {
            let plan = plan(TRASH, &json!({"refs": refs(count)})).unwrap();
            assert_eq!(plan.refs.len(), usize::try_from(count).unwrap());
        }
        for bad in [
            json!({"refs": []}),
            json!({"refs": refs(501)}),
            json!({}),
            json!({"refs": "x"}),
            json!({"refs": 5}),
        ] {
            assert_eq!(
                plan(TRASH, &bad),
                Err(ToolRefusal::Argument("refs")),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_delete_for_good_stays_at_fifty() {
        assert!(plan(DELETE, &json!({"refs": refs(50)})).is_ok());
        assert_eq!(
            plan(DELETE, &json!({"refs": refs(51)})),
            Err(ToolRefusal::Argument("refs"))
        );
    }

    #[test]
    fn a_long_group_is_split_into_parts_of_fifty() {
        let plan = plan(TRASH, &json!({"refs": refs(120)})).unwrap();
        let jobs = groups(&plan.refs);
        let sizes: Vec<usize> = jobs.iter().map(|(_, _, uids)| uids.len()).collect();
        assert_eq!(sizes, [50, 50, 20]);
        assert_eq!(jobs[2].2.first(), Some(&101));
    }

    fn moved_part(place: u32) -> Option<MailChange> {
        Some(MailChange::Moved(MovedMail {
            account: "m1".to_owned(),
            from: "INBOX".to_owned(),
            to: "Trash".to_owned(),
            places: vec![place],
        }))
    }

    fn places(changed: &MailChanges) -> Vec<u32> {
        use zephium_work_composition::page_assist::undo::{mail_undo, UndoAction};
        match mail_undo(changed) {
            Some(UndoAction::MovedMail { moves }) => {
                moves.into_iter().flat_map(|moved| moved.places).collect()
            }
            _ => Vec::new(),
        }
    }

    #[tokio::test]
    async fn a_failure_in_the_third_part_keeps_an_undo_for_the_first_two() {
        let (done, changed) = (AtomicUsize::new(0), MailChanges::default());
        let result = noted_parts(
            vec![1, 2, 3, 4],
            &done,
            &changed,
            |_| 50,
            |part| async move {
                if part == 3 {
                    Err(())
                } else {
                    Ok(moved_part(part))
                }
            },
        )
        .await;
        assert_eq!(result, Err(()));
        assert_eq!(done.load(Ordering::Relaxed), 100);
        assert_eq!(places(&changed), [1, 2]);
    }

    #[tokio::test]
    async fn a_dropped_run_keeps_an_undo_for_the_finished_parts() {
        let (done, changed) = (AtomicUsize::new(0), MailChanges::default());
        let run = noted_parts(
            vec![1, 2, 3],
            &done,
            &changed,
            |_| 50,
            |part| async move {
                if part == 3 {
                    std::future::pending::<()>().await;
                }
                Ok::<_, ()>(moved_part(part))
            },
        );
        let stopped = tokio::time::timeout(std::time::Duration::from_millis(50), run).await;
        assert!(stopped.is_err());
        assert_eq!(places(&changed), [1, 2]);
    }

    #[test]
    fn a_bad_reference_refuses_the_whole_call() {
        let mut bad_uid = refs(2);
        bad_uid[1]["uid"] = json!(0);
        let mut extra = refs(2);
        extra[0]["bcc"] = json!("a@b.c");
        let mut long = refs(1);
        long[0]["folder"] = json!("f".repeat(257));
        let mut control = refs(1);
        control[0]["account"] = json!("m\u{7}1");
        for (bad, refusal) in [
            (bad_uid, ToolRefusal::Argument("uid")),
            (extra, ToolRefusal::Invalid),
            (long, ToolRefusal::Argument("folder")),
            (control, ToolRefusal::Argument("account")),
            (json!([1]), ToolRefusal::Invalid),
        ] {
            assert_eq!(plan(ARCHIVE, &json!({"refs": bad})), Err(refusal), "{bad}");
        }
    }

    #[test]
    fn duplicate_references_are_merged() {
        let plan = plan(
            MARK_READ,
            &json!({"refs": [reference(5), reference(5), reference(6)], "read": true}),
        )
        .unwrap();
        assert_eq!(plan.refs.len(), 2);
        assert_eq!(plan.action, Action::Organize(AskOrg::MarkRead(true)));
        assert_eq!(
            groups(&plan.refs),
            vec![("m1".to_owned(), "INBOX".to_owned(), vec![5, 6])]
        );
    }

    #[test]
    fn references_are_grouped_by_account_and_folder_in_first_seen_order() {
        let other = json!({"account": "m2", "folder": "INBOX", "uid": 1});
        let sent = json!({"account": "m1", "folder": "Sent", "uid": 3});
        let plan = plan(
            TRASH,
            &json!({"refs": [reference(1), other, sent, reference(2)]}),
        )
        .unwrap();
        assert_eq!(
            groups(&plan.refs),
            vec![
                ("m1".to_owned(), "INBOX".to_owned(), vec![1, 2]),
                ("m2".to_owned(), "INBOX".to_owned(), vec![1]),
                ("m1".to_owned(), "Sent".to_owned(), vec![3]),
            ]
        );
    }

    #[test]
    fn each_tool_takes_its_own_arguments_only() {
        assert_eq!(
            plan(MARK_READ, &json!({"refs": refs(1)})),
            Err(ToolRefusal::Argument("read")),
            "read is required"
        );
        assert_eq!(
            plan(MARK_READ, &json!({"refs": refs(1), "read": "yes"})),
            Err(ToolRefusal::Argument("read"))
        );
        assert_eq!(
            plan(FLAG, &json!({"refs": refs(1), "flagged": false}))
                .unwrap()
                .action,
            Action::Organize(AskOrg::Flag(false))
        );
        assert_eq!(
            plan(
                FLAG,
                &json!({"refs": refs(1), "flagged": true, "read": true})
            ),
            Err(ToolRefusal::Invalid)
        );
        for permanent in [
            json!({"refs": refs(1), "permanent": true}),
            json!({"refs": refs(1), "permanent": false}),
        ] {
            assert_eq!(plan(TRASH, &permanent), Err(ToolRefusal::Invalid));
            assert_eq!(plan(ARCHIVE, &permanent), Err(ToolRefusal::Invalid));
        }
        assert_eq!(
            plan(DELETE, &json!({"refs": refs(1)})).unwrap().action,
            Action::Organize(AskOrg::DeleteForGood)
        );
        assert_eq!(
            plan(DELETE, &json!({"refs": refs(1), "permanent": true})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            plan("mail_empty_trash", &json!({})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_destination_folder_is_checked() {
        let ok = plan(
            MOVE,
            &json!({"refs": refs(1), "to_folder": "Receipts/2026"}),
        )
        .unwrap();
        assert_eq!(
            ok.action,
            Action::Organize(AskOrg::Move("Receipts/2026".to_owned()))
        );
        for bad in [
            json!(""),
            json!("f".repeat(257)),
            json!("a\nb"),
            json!("a\u{0}b"),
            json!(5),
            Value::Null,
        ] {
            assert_eq!(
                plan(MOVE, &json!({"refs": refs(1), "to_folder": bad})),
                Err(ToolRefusal::Argument("to_folder")),
                "{bad}"
            );
        }
        assert_eq!(
            plan(MOVE, &json!({"refs": refs(1)})),
            Err(ToolRefusal::Argument("to_folder"))
        );
        assert!(plan(
            MOVE,
            &json!({"refs": refs(1), "to_folder": "f".repeat(256)})
        )
        .is_ok());
    }

    #[test]
    fn the_gates_come_before_the_arguments_in_the_preview_and_the_run() {
        for tool in [
            MARK_READ, FLAG, MOVE, ARCHIVE, TRASH, DELETE, JUNK, NOT_JUNK, RESTORE, COPY,
        ] {
            assert_eq!(
                check(true, true, tool, &json!({"junk": 1})).map(|_| ()),
                Err(ToolRefusal::Private),
                "{tool}"
            );
            assert_eq!(
                check(false, false, tool, &json!({"junk": 1})).map(|_| ()),
                Err(ToolRefusal::Disabled),
                "{tool}"
            );
        }
        assert!(check(false, true, TRASH, &json!({"refs": refs(1)})).is_ok());
    }

    #[test]
    fn the_preview_shows_a_count_and_a_folder_and_never_a_subject() {
        let plan_ = plan(MOVE, &json!({"refs": refs(3), "to_folder": "Archive 2026"})).unwrap();
        let preview = preview_of(MOVE, &plan_);
        assert_eq!(preview.label, "Move mail");
        assert_eq!(
            preview.rows,
            [
                ("Messages".to_owned(), "3".to_owned()),
                ("To".to_owned(), "Archive 2026".to_owned()),
            ]
        );
        assert!(preview.body.is_none());
        let trash = preview_of(TRASH, &plan(TRASH, &json!({"refs": refs(1)})).unwrap());
        assert_eq!(trash.label, "Move mail to Trash");
        assert_eq!(trash.rows, [("Messages".to_owned(), "1".to_owned())]);
        for (tool, text) in [
            (MARK_READ, "Mark mail as read"),
            (FLAG, "Flag mail"),
            (ARCHIVE, "Archive mail"),
            (JUNK, "Mark as junk"),
            (NOT_JUNK, "Not junk"),
            (RESTORE, "Restore from Trash"),
            (COPY, "Copy mail"),
        ] {
            assert_eq!(label(tool), text);
        }
    }

    #[test]
    fn a_copy_shows_its_folder_and_a_junk_call_has_no_folder() {
        let copy = plan(COPY, &json!({"refs": refs(2), "to_folder": "Archive 2026"})).unwrap();
        let preview = preview_of(COPY, &copy);
        assert_eq!(preview.label, "Copy mail");
        assert_eq!(
            preview.rows,
            [
                ("Messages".to_owned(), "2".to_owned()),
                ("To".to_owned(), "Archive 2026".to_owned()),
            ]
        );
        assert_eq!(preview.items, 2);
        let junk = plan(JUNK, &json!({"refs": refs(2)})).unwrap();
        assert_eq!(junk.action, Action::Organize(AskOrg::Junk));
        assert_eq!(
            preview_of(JUNK, &junk).rows,
            [("Messages".to_owned(), "2".to_owned())]
        );
        assert_eq!(
            plan(NOT_JUNK, &json!({"refs": refs(1)})).unwrap().action,
            Action::Organize(AskOrg::NotJunk)
        );
        assert_eq!(
            plan(RESTORE, &json!({"refs": refs(1)})).unwrap().action,
            Action::Organize(AskOrg::Restore)
        );
    }

    #[test]
    fn a_copy_never_targets_the_folder_a_message_is_in() {
        let same = json!([{"account": "m1", "folder": "Archive", "uid": 1}]);
        assert_eq!(
            plan(COPY, &json!({"refs": same, "to_folder": "Archive"})),
            Err(ToolRefusal::Invalid)
        );
        let other = plan(COPY, &json!({"refs": same, "to_folder": "Work"})).unwrap();
        assert_eq!(other.action, Action::Copy("Work".to_owned()));
        assert_eq!(
            plan(COPY, &json!({"refs": refs(1)})),
            Err(ToolRefusal::Argument("to_folder"))
        );
        assert_eq!(
            plan(
                COPY,
                &json!({"refs": refs(1), "to_folder": "X", "permanent": true})
            ),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_copy_runs_in_parts_per_account_and_folder_and_says_the_originals_stay() {
        let other = json!({"account": "m2", "folder": "INBOX", "uid": 1});
        let copy = plan(
            COPY,
            &json!({"refs": [reference(1), other, reference(2)], "to_folder": "Work"}),
        )
        .unwrap();
        let parts: Vec<(String, String, usize)> = copy_parts(&copy.refs)
            .iter()
            .map(|part| (part[0].account.clone(), part[0].folder.clone(), part.len()))
            .collect();
        assert_eq!(
            parts,
            [
                ("m1".to_owned(), "INBOX".to_owned(), 2),
                ("m2".to_owned(), "INBOX".to_owned(), 1),
            ]
        );
        assert_eq!(
            copied_text(3, false),
            "Done: 3 message(s) copied; the originals stay."
        );
        assert_eq!(
            copied_text(50, true),
            "Done: 50 message(s) copied; the originals stay; the rest was not done."
        );
    }

    #[test]
    fn the_sort_rows_name_the_new_tools_outside_too() {
        for (action, inner) in [
            ("junk", JUNK),
            ("not_junk", NOT_JUNK),
            ("restore", RESTORE),
            ("copy", COPY),
        ] {
            assert!(
                ROWS.iter().any(|row| row.group == "mail_sort"
                    && row.action == action
                    && row.inner == inner
                    && row.outside),
                "{action}"
            );
        }
    }

    #[test]
    fn every_change_counts_its_messages() {
        let cases = [
            (MARK_READ, json!({"refs": refs(2), "read": true})),
            (FLAG, json!({"refs": refs(2), "flagged": true})),
            (MOVE, json!({"refs": refs(2), "to_folder": "Archive"})),
            (ARCHIVE, json!({"refs": refs(2)})),
            (TRASH, json!({"refs": refs(2)})),
            (DELETE, json!({"refs": refs(2)})),
            (JUNK, json!({"refs": refs(2)})),
            (NOT_JUNK, json!({"refs": refs(2)})),
            (RESTORE, json!({"refs": refs(2)})),
            (COPY, json!({"refs": refs(2), "to_folder": "Archive"})),
        ];
        for (tool, args) in cases {
            let risk = tool_specs()
                .into_iter()
                .find(|spec| spec.def.name == tool)
                .unwrap()
                .risk;
            assert!(!risk.is_look(), "{tool}");
            let plan = plan(tool, &args).unwrap();
            assert_eq!(preview_of(tool, &plan).items, 2, "{tool}");
        }
        let one = plan(TRASH, &json!({"refs": refs(1)})).unwrap();
        assert_eq!(preview_of(TRASH, &one).items, 1);
    }

    #[test]
    fn the_result_counts_done_messages() {
        assert_eq!(done_text(3), "Done: 3 message(s)");
    }

    #[test]
    fn a_missing_trash_folder_is_not_available_and_never_a_permanent_delete() {
        use crate::mail::MailErrorV1 as E;
        assert_eq!(organize_refusal(E::NoTrash), ToolRefusal::Unavailable);
        assert_eq!(organize_refusal(E::Private), ToolRefusal::Private);
        assert_eq!(organize_refusal(E::NotFound), ToolRefusal::NotFound);
        // The Mail wrapper behind these tools calls the module's delete, which
        // expunges, in one place only: `mail_delete`'s.
        let source = include_str!("../mail.rs");
        let wrapper = source
            .split("mod ask_tools")
            .nth(1)
            .expect("the Ask tool wrappers live in mail.rs");
        assert!(wrapper.contains("// ask_tools ends here"), "end marker");
        let wrapper = wrapper
            .split("// ask_tools ends here")
            .next()
            .expect("the module has an end marker");
        assert_eq!(wrapper.matches(".delete(").count(), 1, "one engine delete");
        assert!(!wrapper.contains("expunge"), "no expunge");
        assert!(!wrapper.contains("permanent: true"), "no permanent delete");
    }

    #[test]
    fn a_missing_spam_or_archive_folder_is_said_in_words() {
        use crate::mail::MailErrorV1 as E;
        assert_eq!(
            failed_text(&AskOrg::Junk, E::Unsupported, 0),
            Err(ToolRefusal::Because(NO_JUNK_FOLDER))
        );
        assert_eq!(
            failed_text(&AskOrg::Junk, E::Unsupported, 2),
            Ok(format!(
                "Done: 2 message(s); the rest was not done. {NO_JUNK_FOLDER}"
            ))
        );
        assert_eq!(
            failed_text(&AskOrg::Archive, E::Unsupported, 0),
            Err(ToolRefusal::Because(NO_ARCHIVE_FOLDER))
        );
        assert_eq!(
            failed_text(&AskOrg::Junk, E::NotFound, 0),
            Err(ToolRefusal::NotFound)
        );
    }

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|path| (*path).to_owned()).collect()
    }

    fn folders(list: &[&str]) -> Folders {
        list.iter().map(|path| ((*path).to_owned(), None)).collect()
    }

    #[test]
    fn a_move_needs_the_folder_in_every_account_or_nothing_moves() {
        let both = vec![
            ("m1".to_owned(), folders(&["INBOX", "Receipts"])),
            ("m2".to_owned(), folders(&["receipts"])),
        ];
        assert_eq!(
            move_targets("Receipts", &both),
            Ok(vec![
                ("m1".to_owned(), "Receipts".to_owned()),
                ("m2".to_owned(), "receipts".to_owned()),
            ])
        );
        let one_missing = vec![
            ("m1".to_owned(), folders(&["Receipts"])),
            ("m2".to_owned(), folders(&["INBOX", "Sent"])),
            ("m3".to_owned(), folders(&["Nope"])),
        ];
        assert_eq!(
            move_targets("Receipts", &one_missing),
            Err(NoTarget::Missing(paths(&["INBOX", "Sent"])))
        );
        let two = vec![("m1".to_owned(), folders(&["Work/Bills", "Home/Bills"]))];
        assert_eq!(
            move_targets("Bills", &two),
            Err(NoTarget::Several(
                "Work/Bills".to_owned(),
                "Home/Bills".to_owned()
            ))
        );
    }

    #[test]
    fn the_no_folder_answer_lists_at_most_sixty_paths_one_per_line() {
        let folders: Vec<String> = (0..70).map(|index| format!("F{index}")).collect();
        let text = no_folder_text(&folders);
        assert!(text.starts_with("There is no folder with this name. Folders: F0\nF1\n"));
        assert_eq!(text.lines().count(), 60);
        assert_eq!(
            no_folder_text(&[]),
            "There is no folder with this name. Folders: "
        );
        assert_eq!(
            no_folder_text(&paths(&["Work\nSecret"])),
            "There is no folder with this name. Folders: Work Secret"
        );
    }

    #[test]
    fn short_and_mixed_refs_count_emails_and_merge_duplicates() {
        let five_hundred: Vec<u32> = (1..=500).collect();
        let ok = plan(
            TRASH,
            &json!({"refs": [{"account": "m1", "folder": "INBOX", "uids": five_hundred}]}),
        )
        .unwrap();
        assert_eq!(ok.refs.len(), 500);
        assert_eq!(preview_of(TRASH, &ok).items, 500);

        let five_hundred_one: Vec<u32> = (1..=501).collect();
        assert_eq!(
            plan(
                TRASH,
                &json!({"refs": [{"account": "m1", "folder": "INBOX", "uids": five_hundred_one}]})
            ),
            Err(ToolRefusal::Argument("refs"))
        );

        let fifty: Vec<u32> = (1..=50).collect();
        assert!(plan(
            DELETE,
            &json!({"refs": [{"account": "m1", "folder": "Trash", "uids": fifty}]})
        )
        .is_ok());
        let fifty_one: Vec<u32> = (1..=51).collect();
        assert_eq!(
            plan(
                DELETE,
                &json!({"refs": [{"account": "m1", "folder": "Trash", "uids": fifty_one}]})
            ),
            Err(ToolRefusal::Argument("refs"))
        );

        let mixed = plan(
            TRASH,
            &json!({"refs": [
                {"account": "m1", "folder": "INBOX", "uids": [1, 2, 1]},
                reference(2),
                reference(3),
            ]}),
        )
        .unwrap();
        assert_eq!(
            groups(&mixed.refs),
            vec![("m1".to_owned(), "INBOX".to_owned(), vec![1, 2, 3])]
        );
    }

    fn matched(uid: u32, from: &str, folder: &str) -> AskMatched {
        AskMatched {
            header: crate::mail::AskHeader {
                account: "m1".to_owned(),
                folder: folder.to_owned(),
                uid,
                from: from.to_owned(),
                subject: "Needle".to_owned(),
                date: Some(1_700_000_000 + i64::from(uid) * 86_400),
                unread: true,
            },
            flagged: false,
        }
    }

    fn matches(count: u32) -> Vec<AskMatched> {
        (1..=count)
            .map(|uid| matched(uid, "Shop <s@c.de>", "INBOX"))
            .collect()
    }

    #[test]
    fn six_tools_take_a_match_and_delete_for_good_never_does() {
        let by = json!({"query": "from:shop", "unread_only": true});
        for (tool, args) in [
            (MARK_READ, json!({"match": by, "read": true})),
            (FLAG, json!({"match": by, "flagged": true})),
            (MOVE, json!({"match": by, "to_folder": "Work"})),
            (ARCHIVE, json!({"match": by, "refs": null})),
            (TRASH, json!({"match": by})),
            (JUNK, json!({"match": by})),
        ] {
            let plan = plan(tool, &args).unwrap();
            assert!(plan.refs.is_empty(), "{tool}");
            let search = plan.matching.unwrap();
            assert_eq!(search.query.as_deref(), Some("from:shop"), "{tool}");
            assert!(search.unread_only, "{tool}");
        }
        for tool in [DELETE, NOT_JUNK, RESTORE] {
            assert_eq!(
                plan(tool, &json!({"match": by})),
                Err(ToolRefusal::Invalid),
                "{tool}"
            );
        }
        assert_eq!(
            plan(COPY, &json!({"match": by, "to_folder": "Work"})),
            Err(ToolRefusal::Invalid)
        );
        for spec in tool_specs() {
            let has = spec.def.schema["properties"].get("match").is_some();
            assert_eq!(has, takes_match(&spec.def.name), "{}", spec.def.name);
        }
    }

    #[test]
    fn a_match_that_names_no_emails_or_comes_with_refs_is_refused() {
        for wide in [
            json!({}),
            json!({"account": "m1"}),
            json!({"account": "m1", "unread_only": false}),
            json!({"query": null}),
        ] {
            assert_eq!(
                plan(TRASH, &json!({"match": wide})),
                Err(ToolRefusal::Because(TOO_WIDE)),
                "{wide}"
            );
        }
        assert!(plan(TRASH, &json!({"match": {"query": "  "}})).is_err());
        assert_eq!(
            plan(
                TRASH,
                &json!({"refs": refs(1), "match": {"folder": "INBOX"}})
            ),
            Err(ToolRefusal::Because(EITHER))
        );
        for bad in [json!("x"), json!([]), json!({"folder": "A", "limit": 5})] {
            assert!(
                matches!(
                    plan(TRASH, &json!({"match": bad})),
                    Err(ToolRefusal::Argument(_))
                ),
                "{bad}"
            );
        }
        assert_eq!(
            plan(
                TRASH,
                &json!({"match": {"folder": "A", "unread_only": "yes"}})
            ),
            Err(ToolRefusal::Argument("unread_only"))
        );
    }

    #[test]
    fn a_match_takes_the_newest_five_hundred_and_says_how_many_are_left() {
        let all = chosen(matches(200), false);
        assert_eq!((all.refs.len(), all.left), (200, 0));
        assert_eq!(left_text(&all), "");
        assert!(all.rows.iter().all(|(label, _)| label != "Not included"));

        let many = chosen(matches(730), false);
        assert_eq!((many.refs.len(), many.left), (500, 230));
        assert_eq!(many.refs[0].uid, 730, "newest first");
        assert!(many.rows.contains(&(
            "Not included".to_owned(),
            "230 more; one step takes 500".to_owned()
        )));
        assert_eq!(
            left_text(&many),
            "\n230 more email(s) match. Call again for them."
        );
        assert!(left_text(&chosen(matches(730), true)).contains("At least 230"));
    }

    #[test]
    fn the_card_of_a_match_counts_ten_senders_and_shows_dates_but_no_subject() {
        let mut emails = vec![
            matched(40, "Anna <a@b.de>", "INBOX"),
            matched(41, "Anna <a@b.de>", "INBOX"),
        ];
        emails.extend((1..=12).map(|uid| matched(uid, &format!("S{uid}"), "INBOX")));
        let found = chosen(emails, false);
        let senders = &found.rows[0].1;
        assert!(
            senders.starts_with("Anna <a@b.de> (2); S12 (1)"),
            "{senders}"
        );
        assert!(senders.ends_with("; and 3 more senders"), "{senders}");
        assert_eq!(senders.split("; ").count(), 11);
        assert_eq!(
            found.rows[1..],
            [
                ("Newest".to_owned(), "2023-12-25".to_owned()),
                ("Oldest".to_owned(), "2023-11-15".to_owned()),
            ]
        );
        assert!(!format!("{:?}", found.rows).contains("Needle"));
    }

    #[test]
    fn the_run_gets_exactly_the_list_of_its_own_card_once() {
        let (call, other) = (Arc::new(AtomicUsize::new(0)), Arc::default());
        keep(&call, chosen(matches(1), false));
        // The card is shown again: its newer list counts.
        let shown = chosen(matches(3), false);
        keep(&call, shown.clone());
        assert_eq!(take(&other), None, "another call has no list");
        // The run gets a copy of the request, with the same counter.
        assert_eq!(take(&Arc::clone(&call)), Some(shown));
        assert_eq!(take(&call), None, "a list runs once");
    }

    #[test]
    fn an_email_that_has_gone_is_left_out_and_a_new_one_is_not_added() {
        let part = chosen(matches(3), false).refs;
        let uids: Vec<u32> = present(
            part,
            &[(3, true, false), (1, false, false), (9, false, false)],
        )
        .iter()
        .map(|reference| reference.uid)
        .collect();
        assert_eq!(uids, [3, 1]);
    }

    #[test]
    fn a_match_leaves_out_what_is_already_as_asked() {
        let folders = [("Bin".to_owned(), Some("trash")), ("Work".to_owned(), None)];
        let (inbox, binned) = (matched(1, "S", "INBOX"), matched(2, "S", "Bin"));
        let place = place_of(&AskOrg::Trash, &folders);
        assert_eq!(place.as_deref(), Some("Bin"));
        assert!(needs(&AskOrg::Trash, place.as_deref(), &inbox));
        assert!(!needs(&AskOrg::Trash, place.as_deref(), &binned));
        assert_eq!(
            place_of(&AskOrg::Move("work".to_owned()), &folders).as_deref(),
            Some("Work")
        );
        assert_eq!(place_of(&AskOrg::Archive, &folders), None);
        assert!(needs(&AskOrg::MarkRead(true), None, &inbox));
        assert!(!needs(&AskOrg::MarkRead(false), None, &inbox));
        assert!(needs(&AskOrg::Flag(true), None, &inbox));
        assert!(!needs(&AskOrg::Flag(false), None, &inbox));
    }

    #[tokio::test]
    async fn two_hundred_matched_emails_leave_one_undo_for_all() {
        let found = chosen(matches(200), false);
        let (done, changed) = (AtomicUsize::new(0), MailChanges::default());
        let result = noted_parts(
            groups(&found.refs),
            &done,
            &changed,
            |(_, _, uids)| uids.len(),
            |(account, from, uids)| async move {
                Ok::<_, ()>(Some(MailChange::Moved(MovedMail {
                    account,
                    from,
                    to: "Trash".to_owned(),
                    places: uids,
                })))
            },
        )
        .await;
        assert_eq!(result, Ok(()));
        assert_eq!(done.load(Ordering::Relaxed), 200);
        assert_eq!(places(&changed).len(), 200);
    }

    #[test]
    fn the_tools_are_closed_and_only_delete_is_destructive() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 10);
        for tool in &specs {
            assert_eq!(tool.source, Source::Mail);
            let risk = if tool.def.name == DELETE {
                Risk::Destructive
            } else {
                Risk::Change
            };
            assert_eq!(tool.risk, risk);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
    }
}
