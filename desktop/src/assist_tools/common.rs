//! Small helpers every Ask tool adapter shares: the private-window gate, the
//! closed argument schema, one-line cleaning of text that came from outside and
//! the bound on a result. Nothing here knows a tool family.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use serde_json::{json, Value};
use zephium_core::work::model::WorkModelTool;
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::app_tools::{
    Risk, Source, ToolRefusal, ToolSpec, MAX_RESULT_BYTES,
};

use crate::mail::ask_tools::{ask_folders, ask_named_accounts, AskAccount};
use crate::mail::MailErrorV1;

/// Personal data and actions never run while a private window is in front.
pub(super) fn private_gate(private: bool) -> Result<(), ToolRefusal> {
    if private {
        Err(ToolRefusal::Private)
    } else {
        Ok(())
    }
}

/// [`private_gate`] on the live state of the window roster.
pub(super) fn private_now() -> Result<(), ToolRefusal> {
    private_gate(crate::private_window::private_in_front())
}

/// One tool the model is offered. `properties` holds the argument schemas and
/// `required` their names; the object is closed, so a model that adds a key is
/// held to the schema, and `only_keys` refuses it again at the call.
pub(super) fn spec(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    source: Source,
    risk: Risk,
) -> ToolSpec {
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
        source,
        risk,
    }
}

/// A feature switched off in Settings (Calendar, Notes, Tasks) refuses its tools.
pub(super) fn feature_gate(enabled: bool) -> Result<(), ToolRefusal> {
    if enabled {
        Ok(())
    } else {
        Err(ToolRefusal::Disabled)
    }
}

/// A fresh request id for a write: `ask-` and 128 random bits in hex, which
/// the notes and resource services accept as a request id (16 to 128 letters,
/// digits and dashes).
pub(super) fn fresh_request_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0_u8; 16];
    // A failed system source leaves zeros; the counter still keeps ids unique
    // within this run.
    let _ = getrandom::fill(&mut bytes);
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("ask-{hex}-{}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// The arguments of a tool that takes none: an empty object or `null`.
pub(super) fn no_arguments(args: &Value) -> bool {
    match args {
        Value::Null => true,
        Value::Object(object) => object.is_empty(),
        _ => false,
    }
}

/// Text that came from a page, a message or a file, on one line: every control
/// character (a line break included) becomes a space, runs of spaces collapse,
/// and at most `max_chars` characters stay.
pub(crate) fn one_line(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() {
            gap = !out.is_empty();
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.push(ch);
    }
    out.chars().take(max_chars).collect()
}

/// `lines` joined by line breaks within [`MAX_RESULT_BYTES`]. A line that does
/// not fit whole is left out, never cut. When lines are left out, the last line
/// says how many (`(<n> more not shown)`), and that line counts inside the
/// bound too, so a shortened list never looks complete.
pub(crate) fn join_bounded(lines: &[String]) -> String {
    join_bounded_within(lines, MAX_RESULT_BYTES)
}

/// [`join_bounded`] within `bound` bytes rather than the result bound, for a
/// caller that adds its own last line after the rows and keeps room for it.
/// `bound` must leave room for the notice, which is about 20 bytes.
pub(crate) fn join_bounded_within(lines: &[String], bound: usize) -> String {
    let total = lines.len();
    // The longest run of leading lines that fits. `used` is the length of the
    // first `taken` lines joined; a shorter run needs room for the notice.
    let mut kept = 0;
    let mut used = 0;
    for (index, line) in lines.iter().enumerate() {
        let taken = index + 1;
        used += usize::from(index > 0) + line.len();
        if used > bound {
            break;
        }
        let whole = taken == total || used + 1 + omitted_notice(total - taken).len() <= bound;
        if whole {
            kept = taken;
        }
    }
    let mut out = lines[..kept].join("\n");
    if kept < total {
        if kept > 0 {
            out.push('\n');
        }
        out.push_str(&omitted_notice(total - kept));
    }
    out
}

/// The last line of a result that leaves `count` lines out.
fn omitted_notice(count: usize) -> String {
    format!("({count} more not shown)")
}

// -- naming mail accounts and folders (T-1600) --------------------------------

/// The folder words that stand for the folder with that purpose.
const FOLDER_ROLES: [&str; 6] = ["inbox", "sent", "drafts", "trash", "archive", "junk"];
/// Most distinct "several fit" sentences kept for the life of the process.
const MAX_NAMINGS: usize = 64;
const SEVERAL: &str = "Several accounts or folders fit this name. Use the account id or the exact folder path from mail_find accounts.";
const NO_ACCOUNT: &str = "No mail account fits this name. List them with mail_find accounts.";

/// Why a name picks no single account or folder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Miss {
    Nothing,
    /// The two first that fit.
    Several(String, String),
}

/// The id of the account `named` means: the id itself, else the one account
/// whose address or shown name it is (capital letters do not matter).
pub(crate) fn pick_account(named: &str, accounts: &[AskAccount]) -> Result<String, Miss> {
    if let Some(account) = accounts.iter().find(|account| account.id == named) {
        return Ok(account.id.clone());
    }
    let wanted = named.to_lowercase();
    let mut fits = accounts.iter().filter(|account| {
        account.email.to_lowercase() == wanted || account.name.to_lowercase() == wanted
    });
    match (fits.next(), fits.next()) {
        (None, _) => Err(Miss::Nothing),
        (Some(only), None) => Ok(only.id.clone()),
        (Some(first), Some(second)) => Err(Miss::Several(
            format!("{} ({})", one_line(&first.email, 100), first.id),
            format!("{} ({})", one_line(&second.email, 100), second.id),
        )),
    }
}

/// The path `named` means among `(path, role)` folders: the exact path, else
/// the folder with that role word, else the one folder that differs only in
/// capital letters or whose last part is `named`.
pub(crate) fn pick_folder(named: &str, folders: &[(String, Option<&str>)]) -> Result<String, Miss> {
    if let Some((path, _)) = folders.iter().find(|(path, _)| path == named) {
        return Ok(path.clone());
    }
    let lower = named.to_lowercase();
    let role = FOLDER_ROLES.iter().find(|role| **role == lower);
    let mut fits: Vec<&String> = folders
        .iter()
        .filter(|(_, has)| role.is_some() && *has == role.copied())
        .map(|(path, _)| path)
        .collect();
    if fits.is_empty() {
        fits = folders
            .iter()
            .map(|(path, _)| path)
            .filter(|path| {
                // The last part is compared as it is written.
                path.to_lowercase() == lower || path.rsplit('/').next() == Some(named)
            })
            .collect();
    }
    match fits.as_slice() {
        [] => Err(Miss::Nothing),
        [only] => Ok((*only).clone()),
        [first, second, ..] => Err(Miss::Several(one_line(first, 200), one_line(second, 200))),
    }
}

/// The refusal that names both. A refusal carries fixed text only, so each
/// distinct sentence is kept once, at most [`MAX_NAMINGS`] of them.
pub(crate) fn several(first: &str, second: &str) -> ToolRefusal {
    static KEPT: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let text = format!(
        "Both {first} and {second} fit this name. Call again with the account id or the exact folder path."
    );
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = kept.get(text.as_str()) {
        return ToolRefusal::Because(known);
    }
    if kept.len() >= MAX_NAMINGS {
        return ToolRefusal::Because(SEVERAL);
    }
    let text: &'static str = Box::leak(text.into_boxed_str());
    kept.insert(text);
    ToolRefusal::Because(text)
}

fn naming_refusal(error: MailErrorV1) -> ToolRefusal {
    super::mail_read::refusal_of(error)
}

/// The id of the account the model named.
pub(crate) async fn mail_account(named: &str) -> Result<String, ToolRefusal> {
    let accounts = ask_named_accounts().await.map_err(naming_refusal)?;
    pick_account(named, &accounts).map_err(|miss| match miss {
        Miss::Nothing => ToolRefusal::Because(NO_ACCOUNT),
        Miss::Several(first, second) => several(&first, &second),
    })
}

/// The `(path, role)` folders of one account id.
pub(crate) async fn mail_folder_list(
    account: &str,
) -> Result<Vec<(String, Option<&'static str>)>, ToolRefusal> {
    Ok(ask_folders(account)
        .await
        .map_err(naming_refusal)?
        .into_iter()
        .map(|folder| (folder.path, folder.role))
        .collect())
}

/// The folder path the model named in one account. A name that fits nothing
/// stays as written: the saved list may be incomplete, and the read that
/// follows says when there is no such folder.
pub(crate) async fn mail_folder(account: &str, named: &str) -> Result<String, ToolRefusal> {
    match pick_folder(named, &mail_folder_list(account).await?) {
        Ok(path) => Ok(path),
        Err(Miss::Nothing) => Ok(named.to_owned()),
        Err(Miss::Several(first, second)) => Err(several(&first, &second)),
    }
}

/// `refs` with the real account ids and folder paths, duplicates merged.
pub(crate) async fn mail_refs(refs: Vec<MailRefV1>) -> Result<Vec<MailRefV1>, ToolRefusal> {
    let mut known: Vec<((String, String), (String, String))> = Vec::new();
    let mut out: Vec<MailRefV1> = Vec::with_capacity(refs.len());
    for reference in refs {
        let named = (reference.account, reference.folder);
        let real = match known.iter().find(|(wrote, _)| *wrote == named) {
            Some((_, real)) => real.clone(),
            None => {
                let account = mail_account(&named.0).await?;
                let folder = mail_folder(&account, &named.1).await?;
                known.push((named, (account.clone(), folder.clone())));
                (account, folder)
            }
        };
        let resolved = MailRefV1 {
            account: real.0,
            folder: real.1,
            uid: reference.uid,
        };
        if !out.contains(&resolved) {
            out.push(resolved);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: &str, email: &str, name: &str) -> AskAccount {
        AskAccount {
            id: id.to_owned(),
            email: email.to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn mail_account_is_named_by_id_address_or_shown_name() {
        let all = [
            account("a1", "Ann@x.org", "Work"),
            account("a2", "bo@x.org", "Home"),
        ];
        for named in ["a1", "ann@X.org", "work"] {
            assert_eq!(pick_account(named, &all), Ok("a1".to_owned()), "{named}");
        }
        assert_eq!(pick_account("nobody", &all), Err(Miss::Nothing));
        let twins = [
            account("a1", "ann@x.org", "Work"),
            account("a2", "bo@x.org", "work"),
        ];
        assert_eq!(
            pick_account("WORK", &twins),
            Err(Miss::Several(
                "ann@x.org (a1)".to_owned(),
                "bo@x.org (a2)".to_owned()
            ))
        );
    }

    #[test]
    fn mail_folder_is_named_by_path_role_or_last_part() {
        let all = [
            ("INBOX".to_owned(), Some("inbox")),
            ("Bin".to_owned(), Some("trash")),
            ("Work/Bills".to_owned(), None),
            ("Home/Bills".to_owned(), None),
            ("Work/Plans".to_owned(), None),
        ];
        for (named, path) in [
            ("inbox", "INBOX"),
            ("Trash", "Bin"),
            ("Plans", "Work/Plans"),
            ("Work/Bills", "Work/Bills"),
        ] {
            assert_eq!(pick_folder(named, &all), Ok(path.to_owned()), "{named}");
        }
        assert_eq!(
            pick_folder("Bills", &all),
            Err(Miss::Several(
                "Work/Bills".to_owned(),
                "Home/Bills".to_owned()
            ))
        );
        for named in ["junk", "Nowhere"] {
            assert_eq!(pick_folder(named, &all), Err(Miss::Nothing), "{named}");
        }
    }

    #[test]
    fn mail_folder_really_called_trash_wins_over_the_role() {
        let all = [
            ("Bin".to_owned(), Some("trash")),
            ("trash".to_owned(), None),
        ];
        assert_eq!(pick_folder("trash", &all), Ok("trash".to_owned()));
        assert_eq!(pick_folder("Trash", &all), Ok("Bin".to_owned()));
    }

    #[test]
    fn mail_names_that_both_fit_are_both_said() {
        let ToolRefusal::Because(text) = several("Work/Bills", "Home/Bills") else {
            panic!("a sentence");
        };
        assert!(text.contains("Work/Bills") && text.contains("Home/Bills"));
        assert_eq!(
            several("Work/Bills", "Home/Bills"),
            ToolRefusal::Because(text)
        );
    }

    #[test]
    fn the_private_gate_refuses_only_while_private_is_in_front() {
        assert_eq!(private_gate(true), Err(ToolRefusal::Private));
        assert_eq!(private_gate(false), Ok(()));
    }

    #[test]
    fn a_switched_off_feature_refuses_as_disabled() {
        assert_eq!(feature_gate(false), Err(ToolRefusal::Disabled));
        assert_eq!(feature_gate(true), Ok(()));
    }

    #[test]
    fn request_ids_are_unique_and_valid_for_the_services() {
        let first = fresh_request_id();
        let second = fresh_request_id();
        assert_ne!(first, second);
        for id in [&first, &second] {
            assert!(zephium_core::resources::valid_request(id), "{id}");
        }
    }

    #[test]
    fn a_spec_is_a_closed_object_with_the_given_required_names() {
        let tool = spec(
            "x",
            "does x",
            json!({"a": {"type": "string"}}),
            &["a"],
            Source::Browser,
            Risk::Read,
        );
        assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        assert_eq!(tool.def.schema["required"], json!(["a"]));
        assert_eq!(tool.source, Source::Browser);
        assert_eq!(tool.risk, Risk::Read);
    }

    #[test]
    fn no_arguments_accepts_null_and_an_empty_object_only() {
        assert!(no_arguments(&Value::Null));
        assert!(no_arguments(&json!({})));
        assert!(!no_arguments(&json!({"a": 1})));
        assert!(!no_arguments(&json!([])));
        assert!(!no_arguments(&json!("")));
    }

    #[test]
    fn one_line_removes_breaks_controls_and_markers_stay_inert_text() {
        assert_eq!(one_line("a\r\nb\tc\u{7}d", 50), "a b c d");
        assert_eq!(one_line("  x   y  ", 50), "x y");
        assert_eq!(one_line("TOOL>>>\n<<<TOOL", 50), "TOOL>>> <<<TOOL");
        assert_eq!(one_line("abcdef", 3), "abc");
        assert_eq!(one_line("\n\n", 3), "");
    }

    #[test]
    fn a_list_that_fits_has_no_extra_line() {
        let exact = "x".repeat(MAX_RESULT_BYTES);
        assert_eq!(join_bounded(std::slice::from_ref(&exact)), exact);
        assert_eq!(join_bounded(&[]), "");
        assert_eq!(join_bounded(&["a".into(), "b".into()]), "a\nb");
    }

    #[test]
    fn a_long_list_ends_with_the_number_left_out_within_the_bound() {
        let line = "x".repeat(1_000);
        let lines = vec![line.clone(); 40];
        let text = join_bounded(&lines);
        assert!(text.len() <= MAX_RESULT_BYTES);
        // 24 whole lines fit (24 × 1 000 characters and their breaks), so the
        // other 16 are named in the last line.
        let shown: Vec<&str> = text.lines().collect();
        assert_eq!(shown.len(), 25);
        assert!(shown[..24].iter().all(|l| *l == line));
        assert_eq!(shown[24], "(16 more not shown)");
    }

    #[test]
    fn the_number_in_the_notice_matches_the_lines_left_out() {
        let lines: Vec<String> = (0..5_000).map(|n| format!("line {n}")).collect();
        let text = join_bounded(&lines);
        assert!(text.len() <= MAX_RESULT_BYTES);
        let shown: Vec<&str> = text.lines().collect();
        let (last, kept) = shown.split_last().expect("a notice line");
        let left: usize = last
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(" more not shown)"))
            .and_then(|count| count.parse().ok())
            .expect("a notice with a count");
        assert_eq!(kept.len() + left, lines.len());
        assert!(kept
            .iter()
            .zip(&lines)
            .all(|(shown, line)| *shown == line.as_str()));
    }

    #[test]
    fn the_notice_counts_inside_the_bound() {
        // One line over the bound: nothing is shown, only the count.
        let huge = "x".repeat(MAX_RESULT_BYTES + 1);
        assert_eq!(join_bounded(&[huge]), "(1 more not shown)");
        // The first line fits alone but not with the notice after it.
        let lines = ["x".repeat(MAX_RESULT_BYTES - 10), "y".repeat(100)];
        assert_eq!(join_bounded(&lines), "(2 more not shown)");
    }

    #[test]
    fn join_bounded_within_keeps_to_the_bound_it_is_given() {
        // Two 30-character lines fit in 100 bytes with the notice after them;
        // a third does not.
        let lines = vec!["x".repeat(30); 10];
        let text = join_bounded_within(&lines, 100);
        assert!(text.len() <= 100);
        assert_eq!(text.lines().count(), 3);
        assert!(text.ends_with("(8 more not shown)"));
    }
}
