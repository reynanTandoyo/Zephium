//! Mail folders for Ask Zephium (T-1350): `mail_folder_create`,
//! `mail_folder_rename` and `mail_folder_mark_read`. A create or a rename reads the
//! saved folder list again before it answers, so that `mail_move` finds a new
//! folder at once (`mail_ask_folders.rs`). `mail_folder_mark_read` marks every message
//! of one folder read; its card counts the unread ones, and that count is its
//! `items`, so the amount limit applies. None of the three has an undo: a folder
//! made or renamed is not taken back, and a marked folder would need its list of
//! messages kept. The Mail gates (private window, `mail.enabled`) come first, in
//! the preview and in the run (`docs/fork-ai-tools.md`).

use serde_json::{json, Value};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{one_line, spec};
use super::mail_read::{mail_gate, refusal_of};
use crate::mail::ask_folders::{ask_create_folder, ask_mark_folder_read, ask_rename_folder};
use crate::mail::ask_tools::ask_folders;

const CREATE: &str = "mail_folder_create";
const RENAME: &str = "mail_folder_rename";
const READ: &str = "mail_folder_mark_read";
/// Most characters of an account id.
const MAX_ACCOUNT: usize = 64;
/// Most characters of a folder path.
const MAX_PATH: usize = 256;
/// Most characters of one folder name.
const MAX_NAME: usize = 100;
/// What a card shows for no parent folder.
const TOP_LEVEL: &str = "Top level";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_manage",
        action: "create_folder",
        inner: "mail_folder_create",
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "rename_folder",
        inner: "mail_folder_rename",
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "mark_folder_read",
        inner: "mail_folder_mark_read",
        outside: true,
    },
];

pub(crate) struct MailFoldersTools {
    app: tauri::AppHandle,
}

impl MailFoldersTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// What a checked call does, with its arguments as the tool takes them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Plan {
    Create {
        account: String,
        parent: Option<String>,
        name: String,
    },
    Rename {
        account: String,
        path: String,
        new_parent: Option<String>,
        new_name: String,
    },
    Read {
        account: String,
        folder: String,
    },
}

/// Text of 1 to `max` characters, trimmed, with no control character at all (a
/// line break or a tab too), so that a name stays on one line.
fn line_arg(args: &Value, key: &'static str, max: usize) -> Result<String, ToolRefusal> {
    str_arg(args, key, max)
        .filter(|text| !text.chars().any(char::is_control))
        .ok_or(ToolRefusal::Argument(key))
}

/// [`line_arg`] for an argument that may be left out or be `null`.
fn optional_arg(
    args: &Value,
    key: &'static str,
    max: usize,
) -> Result<Option<String>, ToolRefusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => line_arg(args, key, max).map(Some),
    }
}

/// The checked plan of `tool`, or why it is refused. No gate, no store.
fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        CREATE => &["account", "parent", "name"],
        RENAME => &["account", "path", "new_parent", "new_name"],
        READ => &["account", "folder"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    let account = line_arg(args, "account", MAX_ACCOUNT)?;
    Ok(match tool {
        CREATE => Plan::Create {
            account,
            parent: optional_arg(args, "parent", MAX_PATH)?,
            name: line_arg(args, "name", MAX_NAME)?,
        },
        RENAME => Plan::Rename {
            account,
            path: line_arg(args, "path", MAX_PATH)?,
            new_parent: optional_arg(args, "new_parent", MAX_PATH)?,
            new_name: line_arg(args, "new_name", MAX_NAME)?,
        },
        _ => Plan::Read {
            account,
            folder: line_arg(args, "folder", MAX_PATH)?,
        },
    })
}

/// Gates first, then the arguments; shared by the preview and the run.
fn check(private: bool, enabled: bool, tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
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

fn label(plan: &Plan) -> &'static str {
    match plan {
        Plan::Create { .. } => "Create folder",
        Plan::Rename { .. } => "Rename folder",
        Plan::Read { .. } => "Mark folder as read",
    }
}

fn account_of(plan: &Plan) -> &str {
    match plan {
        Plan::Create { account, .. }
        | Plan::Rename { account, .. }
        | Plan::Read { account, .. } => account,
    }
}

/// The parent a card shows: its path, or "Top level".
fn parent_text(parent: Option<&str>) -> String {
    parent.map_or_else(|| TOP_LEVEL.to_owned(), |path| one_line(path, MAX_PATH))
}

/// The unread messages of one folder of the saved folder list. A folder that is
/// not in the list is not found.
async fn unread_of(account: &str, folder: &str) -> Result<u32, ToolRefusal> {
    let folders = ask_folders(account).await.map_err(refusal_of)?;
    folders
        .iter()
        .find(|known| known.path == folder)
        .map(|known| known.unread.unwrap_or(0))
        .ok_or(ToolRefusal::NotFound)
}

/// The card of a checked call: the account's name, the folder names and, for a
/// mark, the unread count, which is also the number of things it changes. Never
/// a subject or a message text.
fn card(plan: &Plan, account_name: &str, unread: u32) -> ToolPreview {
    let mut rows = vec![("Account".to_owned(), one_line(account_name, 100))];
    let items = match plan {
        Plan::Create { parent, name, .. } => {
            rows.push(("Parent".to_owned(), parent_text(parent.as_deref())));
            rows.push(("Name".to_owned(), one_line(name, MAX_NAME)));
            1
        }
        Plan::Rename {
            path,
            new_parent,
            new_name,
            ..
        } => {
            rows.push(("Folder".to_owned(), one_line(path, MAX_PATH)));
            rows.push(("New parent".to_owned(), parent_text(new_parent.as_deref())));
            rows.push(("New name".to_owned(), one_line(new_name, MAX_NAME)));
            1
        }
        Plan::Read { folder, .. } => {
            rows.push(("Folder".to_owned(), one_line(folder, MAX_PATH)));
            rows.push(("Unread".to_owned(), unread.to_string()));
            unread
        }
    };
    ToolPreview {
        label: label(plan).to_owned(),
        rows,
        body: None,
        items,
    }
}

/// [`card`] with the account's name and, for a mark, the saved unread count.
async fn preview_of(plan: &Plan) -> Result<ToolPreview, ToolRefusal> {
    let account_name = crate::mail::ask_account_label(account_of(plan))
        .await
        .map_err(refusal_of)?;
    let unread = match plan {
        Plan::Read { account, folder } => unread_of(account, folder).await?,
        _ => 0,
    };
    Ok(card(plan, &account_name, unread))
}

/// The call itself, after the gates and the checks. A create and a rename answer
/// with the new path, so that the next call can name it.
async fn run_plan(app: &tauri::AppHandle, plan: &Plan) -> Result<ToolOutput, ToolRefusal> {
    let content = match plan {
        Plan::Create {
            account,
            parent,
            name,
        } => {
            let path = ask_create_folder(app, account, parent.as_deref(), name)
                .await
                .map_err(refusal_of)?;
            format!("Done: folder created: {}.", one_line(&path, MAX_PATH))
        }
        Plan::Rename {
            account,
            path,
            new_parent,
            new_name,
        } => {
            let renamed = ask_rename_folder(app, account, path, new_parent.as_deref(), new_name)
                .await
                .map_err(refusal_of)?;
            format!("Done: folder renamed to {}.", one_line(&renamed, MAX_PATH))
        }
        Plan::Read { account, folder } => {
            let changed = ask_mark_folder_read(app, account, folder)
                .await
                .map_err(refusal_of)?;
            format!("Done: {changed} message(s) marked as read.")
        }
    };
    Ok(ToolOutput {
        content,
        undo: None,
    })
}

/// A text argument of at most `max` characters.
fn text(max: usize) -> Value {
    json!({"type": "string", "maxLength": max})
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            CREATE,
            "Create a mail folder at the top level or under a parent folder.",
            json!({
                "account": text(MAX_ACCOUNT),
                "parent": text(MAX_PATH),
                "name": text(MAX_NAME)
            }),
            &["account", "name"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            RENAME,
            "Rename a mail folder and move it under another parent, or to the top level. Inbox and special folders cannot be renamed.",
            json!({
                "account": text(MAX_ACCOUNT),
                "path": text(MAX_PATH),
                "new_parent": text(MAX_PATH),
                "new_name": text(MAX_NAME)
            }),
            &["account", "path", "new_name"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            READ,
            "Mark every email of one folder as read. Use a folder path from mail_folders.",
            json!({
                "account": text(MAX_ACCOUNT),
                "folder": text(MAX_PATH)
            }),
            &["account", "folder"],
            Source::Mail,
            Risk::Change,
        ),
    ]
}

impl AppTools for MailFoldersTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let plan = live_check(&request.name, &request.args)?;
            preview_of(&plan).await
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let plan = live_check(&request.name, &request.args)?;
            run_plan(&self.app, &plan).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(count: usize) -> String {
        "x".repeat(count)
    }

    #[test]
    fn a_good_call_gives_its_plan() {
        assert_eq!(
            plan(CREATE, &json!({"account": "m1", "name": "Receipts"})),
            Ok(Plan::Create {
                account: "m1".to_owned(),
                parent: None,
                name: "Receipts".to_owned(),
            })
        );
        assert_eq!(
            plan(
                CREATE,
                &json!({"account": "m1", "parent": "Work", "name": "2026"})
            ),
            Ok(Plan::Create {
                account: "m1".to_owned(),
                parent: Some("Work".to_owned()),
                name: "2026".to_owned(),
            })
        );
        assert_eq!(
            plan(
                RENAME,
                &json!({"account": "m1", "path": "Receipts", "new_name": "Invoices"})
            ),
            Ok(Plan::Rename {
                account: "m1".to_owned(),
                path: "Receipts".to_owned(),
                new_parent: None,
                new_name: "Invoices".to_owned(),
            })
        );
        assert_eq!(
            plan(READ, &json!({"account": "m1", "folder": "INBOX"})),
            Ok(Plan::Read {
                account: "m1".to_owned(),
                folder: "INBOX".to_owned(),
            })
        );
    }

    #[test]
    fn a_missing_or_wrong_argument_is_named() {
        for (tool, args, named) in [
            (CREATE, json!({"name": "R"}), "account"),
            (CREATE, json!({"account": "m1"}), "name"),
            (CREATE, json!({"account": "m1", "name": ""}), "name"),
            (CREATE, json!({"account": "m1", "name": 5}), "name"),
            (CREATE, json!({"account": "m1", "name": "a\nb"}), "name"),
            (
                CREATE,
                json!({"account": "m1", "name": "R", "parent": ""}),
                "parent",
            ),
            (
                CREATE,
                json!({"account": "m1", "name": "R", "parent": 3}),
                "parent",
            ),
            (RENAME, json!({"account": "m1", "new_name": "x"}), "path"),
            (RENAME, json!({"account": "m1", "path": "R"}), "new_name"),
            (
                RENAME,
                json!({"account": "m1", "path": "R", "new_name": "x", "new_parent": "a\tb"}),
                "new_parent",
            ),
            (READ, json!({"folder": "INBOX"}), "account"),
            (READ, json!({"account": "m1"}), "folder"),
            (READ, json!({"account": "m1", "folder": ""}), "folder"),
            (
                READ,
                json!({"account": "m1", "folder": "a\u{0}b"}),
                "folder",
            ),
        ] {
            assert_eq!(
                plan(tool, &args),
                Err(ToolRefusal::Argument(named)),
                "{tool} {args}"
            );
        }
    }

    #[test]
    fn a_too_long_argument_is_named_and_the_limits_are_counted_in_characters() {
        assert!(plan(CREATE, &json!({"account": long(64), "name": long(100)})).is_ok());
        assert!(plan(CREATE, &json!({"account": "m1", "name": "é".repeat(100)})).is_ok());
        assert_eq!(
            plan(CREATE, &json!({"account": long(65), "name": "R"})),
            Err(ToolRefusal::Argument("account"))
        );
        assert_eq!(
            plan(CREATE, &json!({"account": "m1", "name": long(101)})),
            Err(ToolRefusal::Argument("name"))
        );
        assert!(plan(
            RENAME,
            &json!({"account": "m1", "path": long(256), "new_name": "x"})
        )
        .is_ok());
        assert_eq!(
            plan(
                RENAME,
                &json!({"account": "m1", "path": long(257), "new_name": "x"})
            ),
            Err(ToolRefusal::Argument("path"))
        );
        assert_eq!(
            plan(
                RENAME,
                &json!({"account": "m1", "path": "R", "new_name": long(101)})
            ),
            Err(ToolRefusal::Argument("new_name"))
        );
        assert_eq!(
            plan(READ, &json!({"account": "m1", "folder": long(257)})),
            Err(ToolRefusal::Argument("folder"))
        );
    }

    #[test]
    fn unknown_keys_and_other_shapes_are_refused() {
        assert_eq!(
            plan(
                CREATE,
                &json!({"account": "m1", "name": "R", "permanent": true})
            ),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            plan(
                READ,
                &json!({"account": "m1", "folder": "INBOX", "read": true})
            ),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            plan(
                RENAME,
                &json!({"account": "m1", "path": "R", "new_name": "x", "name": "y"})
            ),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            plan(
                CREATE,
                &json!({"account": "m1", "parent": "Work", "name": "2026", "x": null})
            ),
            Err(ToolRefusal::Invalid),
            "no key beyond the schema, even null"
        );
        assert_eq!(plan(READ, &json!([1])), Err(ToolRefusal::Invalid));
        assert_eq!(
            plan("mail_folder_delete", &json!({"account": "m1", "path": "R"})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_gates_come_before_the_arguments() {
        for tool in [CREATE, RENAME, READ] {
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
        assert!(check(
            false,
            true,
            READ,
            &json!({"account": "m1", "folder": "INBOX"})
        )
        .is_ok());
    }

    #[test]
    fn a_card_shows_names_and_counts_and_never_a_message_text() {
        let create = plan(
            CREATE,
            &json!({"account": "m1", "parent": "Work", "name": "2026"}),
        )
        .unwrap();
        let shown = card(&create, "Work account", 0);
        assert_eq!(shown.label, "Create folder");
        assert_eq!(
            shown.rows,
            [
                ("Account".to_owned(), "Work account".to_owned()),
                ("Parent".to_owned(), "Work".to_owned()),
                ("Name".to_owned(), "2026".to_owned()),
            ]
        );
        assert_eq!(shown.items, 1);
        assert!(shown.body.is_none());
        let top = plan(CREATE, &json!({"account": "m1", "name": "R"})).unwrap();
        assert_eq!(
            card(&top, "m1", 0).rows[1],
            ("Parent".to_owned(), TOP_LEVEL.to_owned())
        );
        let rename = plan(
            RENAME,
            &json!({"account": "m1", "path": "Receipts", "new_name": "Invoices"}),
        )
        .unwrap();
        let renamed = card(&rename, "m1", 0);
        assert_eq!(renamed.label, "Rename folder");
        assert_eq!(renamed.items, 1);
        assert_eq!(
            renamed.rows.last(),
            Some(&("New name".to_owned(), "Invoices".to_owned()))
        );
    }

    #[test]
    fn a_mark_counts_its_unread_messages_as_items() {
        let read = plan(READ, &json!({"account": "m1", "folder": "INBOX"})).unwrap();
        let shown = card(&read, "m1", 60);
        assert_eq!(shown.label, "Mark folder as read");
        assert_eq!(shown.items, 60);
        assert_eq!(
            shown.rows.last(),
            Some(&("Unread".to_owned(), "60".to_owned()))
        );
        assert_eq!(card(&read, "m1", 0).items, 0);
    }

    #[test]
    fn the_three_tools_are_closed_mail_changes() {
        let specs = tool_specs();
        let names: Vec<&str> = specs.iter().map(|spec| spec.def.name.as_str()).collect();
        assert_eq!(names, [CREATE, RENAME, READ]);
        for tool in &specs {
            assert_eq!(tool.source, Source::Mail);
            assert_eq!(tool.risk, Risk::Change);
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
        }
    }

    #[test]
    fn the_folder_rows_are_manage_actions_outside_too() {
        assert_eq!(ROWS.len(), 3);
        for (action, inner) in [
            ("create_folder", CREATE),
            ("rename_folder", RENAME),
            ("mark_folder_read", READ),
        ] {
            assert!(
                ROWS.iter().any(|row| row.group == "mail_manage"
                    && row.action == action
                    && row.inner == inner
                    && row.outside),
                "{action}"
            );
        }
    }

    #[test]
    fn a_folder_change_reads_the_saved_list_again_before_it_answers() {
        // A move finds its folder in the saved list (`mail_org::resolve_folder`),
        // so a create or a rename refreshes that list before its answer.
        let source = include_str!("../mail_ask_folders.rs");
        for function in ["fn ask_create_folder", "fn ask_rename_folder"] {
            let body = source
                .split(function)
                .nth(1)
                .expect("the function is in the file")
                .split("\n}\n")
                .next()
                .expect("the function ends");
            assert!(
                body.contains("folders_changed(app, &account)"),
                "{function}"
            );
        }
    }
}
