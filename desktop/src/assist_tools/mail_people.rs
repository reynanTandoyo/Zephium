//! Mail contacts for Ask Zephium and outside AI apps (T-1360, `docs/fork-ai-tools.md`):
//! `mail_contacts` finds addresses that match a text, `mail_contact_save` adds a
//! saved contact or changes the saved name of one, and `mail_contact_remove`
//! removes a saved contact (never an address learned from mail). The Mail work is
//! in `mail_ask_people.rs`. A recipient is checked as `mail_send` checks one. Save
//! and remove are `Change` and have no undo: `page_assist/undo.rs` has no entry for
//! the saved list. The Mail gates (private window, `mail.enabled`) come first, in
//! the preview and in the run.

use serde_json::{json, Value};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{one_line, spec};
use super::mail_read::{mail_gate, refusal_of};
use super::mail_send::address_list;
use crate::mail::ask_people::{
    ask_contacts, ask_remove_contact, ask_save_contact, ask_saved_contacts,
};
use crate::mail::MailContactV1;

const CONTACTS: &str = "mail_contacts";
const SAVE: &str = "mail_contact_save";
const REMOVE: &str = "mail_contact_remove";
/// Most characters of the text a contact search matches.
const MAX_QUERY: usize = 100;
/// Most contacts a search gives when `limit` is left out.
const DEFAULT_LIMIT: u32 = 10;
/// Most contacts a search gives (the same bound as the store's).
const MAX_LIMIT: u32 = zephium_store::mail_cache::MAX_CONTACT_RESULTS;
/// Most characters of an address (the bound of an address in `mail_send`).
const MAX_ADDRESS: usize = 254;
/// Most characters of a contact's name.
const MAX_NAME: usize = zephium_mail::address_book::MAX_CONTACT_NAME_CHARS;
/// What a card shows for a contact without a name.
const NO_NAME: &str = "No name";
/// The answer when no contact matches the text.
const NONE_FOUND: &str = "No contact matches this text.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_look",
        action: "contacts",
        inner: "mail_contacts",
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "save_contact",
        inner: "mail_contact_save",
        outside: true,
    },
    Row {
        group: "mail_manage",
        action: "remove_contact",
        inner: "mail_contact_remove",
        outside: true,
    },
];

/// The tools hold no state: every call reads what it needs from Mail.
pub(crate) struct MailPeopleTools {
    app: tauri::AppHandle,
}

impl MailPeopleTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// What a checked call does, with its arguments as the tool takes them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Plan {
    Find { query: String, limit: u32 },
    Save { name: Option<String>, email: String },
    Remove { email: String },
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

/// An address, checked exactly as a recipient of `mail_send` is (the same
/// `address_list`), and trimmed.
fn email_arg(args: &Value, key: &'static str) -> Result<String, ToolRefusal> {
    let text = args
        .get(key)
        .and_then(Value::as_str)
        .ok_or(ToolRefusal::Argument(key))?;
    address_list(&json!({ "to": [text] }), "to", true)
        .ok()
        .and_then(|list| list.into_iter().next())
        .ok_or(ToolRefusal::Argument(key))
}

/// `limit` from 1 to `MAX_LIMIT`; left out or `null` is `DEFAULT_LIMIT`.
fn limit_arg(args: &Value) -> Result<u32, ToolRefusal> {
    match args.get("limit") {
        None | Some(Value::Null) => Ok(DEFAULT_LIMIT),
        Some(value) => value
            .as_u64()
            .and_then(|limit| u32::try_from(limit).ok())
            .filter(|limit| (1..=MAX_LIMIT).contains(limit))
            .ok_or(ToolRefusal::Argument("limit")),
    }
}

/// The checked plan of `tool`, or why it is refused. No gate, no store.
fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        CONTACTS => &["query", "limit"],
        SAVE => &["email", "name"],
        REMOVE => &["email"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    Ok(match tool {
        CONTACTS => Plan::Find {
            query: line_arg(args, "query", MAX_QUERY)?,
            limit: limit_arg(args)?,
        },
        SAVE => Plan::Save {
            email: email_arg(args, "email")?,
            name: optional_arg(args, "name", MAX_NAME)?,
        },
        _ => Plan::Remove {
            email: email_arg(args, "email")?,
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
        Plan::Find { .. } => "Find contacts",
        Plan::Save { .. } => "Save contact",
        Plan::Remove { .. } => "Remove contact",
    }
}

fn name_text(name: Option<&str>) -> String {
    name.map_or_else(|| NO_NAME.to_owned(), |name| one_line(name, MAX_NAME))
}

fn yes_no(flag: bool) -> &'static str {
    if flag {
        "yes"
    } else {
        "no"
    }
}

/// The saved contact with this address, if there is one (case-insensitive).
fn saved_one(email: &str) -> Result<Option<MailContactV1>, ToolRefusal> {
    Ok(ask_saved_contacts()
        .map_err(refusal_of)?
        .into_iter()
        .find(|known| known.email.eq_ignore_ascii_case(email)))
}

/// The card of a checked call: its fixed label and rows. A save or a remove
/// counts as one change; a search changes nothing. A remove of an address that
/// is not saved is refused here.
async fn preview_of(plan: &Plan) -> Result<ToolPreview, ToolRefusal> {
    let mut rows = Vec::new();
    let items = match plan {
        Plan::Find { query, .. } => {
            rows.push(("Query".to_owned(), one_line(query, MAX_QUERY)));
            0
        }
        Plan::Save { name, email } => {
            let saved = saved_one(email)?;
            let kept = name
                .as_deref()
                .or_else(|| saved.as_ref().and_then(|known| known.name.as_deref()));
            rows.push(("Email".to_owned(), one_line(email, MAX_ADDRESS)));
            rows.push(("Name".to_owned(), name_text(kept)));
            rows.push((
                "Already saved".to_owned(),
                yes_no(saved.is_some()).to_owned(),
            ));
            1
        }
        Plan::Remove { email } => {
            let saved = saved_one(email)?.ok_or(ToolRefusal::NotFound)?;
            rows.push(("Email".to_owned(), one_line(email, MAX_ADDRESS)));
            rows.push(("Name".to_owned(), name_text(saved.name.as_deref())));
            1
        }
    };
    Ok(ToolPreview {
        label: label(plan).to_owned(),
        rows,
        body: None,
        items,
    })
}

/// One line per contact: `Name <address>`, or the address alone. Names come
/// from mail, so each one is cut to a single short line.
fn contact_lines(found: &[MailContactV1]) -> String {
    if found.is_empty() {
        return NONE_FOUND.to_owned();
    }
    found
        .iter()
        .map(|contact| match &contact.name {
            Some(name) => format!(
                "{} <{}>",
                one_line(name, MAX_NAME),
                one_line(&contact.email, MAX_ADDRESS)
            ),
            None => one_line(&contact.email, MAX_ADDRESS),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The call itself, after the gates and the checks. The contact work is in
/// `mail_ask_people.rs`, which checks the saved list again.
async fn run_plan(app: &tauri::AppHandle, plan: &Plan) -> Result<ToolOutput, ToolRefusal> {
    let content = match plan {
        Plan::Find { query, limit } => {
            let found = ask_contacts(query, *limit).await.map_err(refusal_of)?;
            contact_lines(&found)
        }
        Plan::Save { name, email } => {
            ask_save_contact(name.as_deref(), email).map_err(refusal_of)?;
            crate::announce_mail_list(app, "contacts");
            format!("Done: contact saved: {}.", one_line(email, MAX_ADDRESS))
        }
        Plan::Remove { email } => {
            ask_remove_contact(email).map_err(refusal_of)?;
            crate::announce_mail_list(app, "contacts");
            format!("Done: contact removed: {}.", one_line(email, MAX_ADDRESS))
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
            CONTACTS,
            "Find email addresses that match a name or an address start: saved contacts first, then addresses from mail. Use it to find the address before mail_send.",
            json!({
                "query": text(MAX_QUERY),
                "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT}
            }),
            &["query"],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            SAVE,
            "Save a contact with a name, or change the name of the saved contact with this address. Without a name, a saved name stays.",
            json!({
                "email": text(MAX_ADDRESS),
                "name": text(MAX_NAME)
            }),
            &["email"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            REMOVE,
            "Remove a saved contact by its address. Only saved contacts can be removed.",
            json!({"email": text(MAX_ADDRESS)}),
            &["email"],
            Source::Mail,
            Risk::Change,
        ),
    ]
}

impl AppTools for MailPeopleTools {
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
            plan(CONTACTS, &json!({"query": "ann"})),
            Ok(Plan::Find {
                query: "ann".to_owned(),
                limit: DEFAULT_LIMIT,
            })
        );
        assert_eq!(
            plan(CONTACTS, &json!({"query": " ann ", "limit": 20})),
            Ok(Plan::Find {
                query: "ann".to_owned(),
                limit: 20,
            })
        );
        assert_eq!(
            plan(SAVE, &json!({"email": " ann@example.org ", "name": "Ann"})),
            Ok(Plan::Save {
                name: Some("Ann".to_owned()),
                email: "ann@example.org".to_owned(),
            })
        );
        assert_eq!(
            plan(SAVE, &json!({"email": "ann@example.org", "name": null})),
            Ok(Plan::Save {
                name: None,
                email: "ann@example.org".to_owned(),
            })
        );
        assert_eq!(
            plan(REMOVE, &json!({"email": "ann@example.org"})),
            Ok(Plan::Remove {
                email: "ann@example.org".to_owned(),
            })
        );
    }

    #[test]
    fn a_missing_or_wrong_argument_is_named() {
        for (tool, args, named) in [
            (CONTACTS, json!({}), "query"),
            (CONTACTS, json!({"query": ""}), "query"),
            (CONTACTS, json!({"query": 5}), "query"),
            (CONTACTS, json!({"query": "a\nb"}), "query"),
            (CONTACTS, json!({"query": long(MAX_QUERY + 1)}), "query"),
            (CONTACTS, json!({"query": "ann", "limit": 0}), "limit"),
            (CONTACTS, json!({"query": "ann", "limit": 21}), "limit"),
            (CONTACTS, json!({"query": "ann", "limit": "5"}), "limit"),
            (CONTACTS, json!({"query": "ann", "limit": 2.5}), "limit"),
            (SAVE, json!({"name": "Ann"}), "email"),
            (SAVE, json!({"email": "not an address"}), "email"),
            (SAVE, json!({"email": "a b@example.org"}), "email"),
            (SAVE, json!({"email": "a@example.org", "name": ""}), "name"),
            (
                SAVE,
                json!({"email": "a@example.org", "name": "A\nBcc: x"}),
                "name",
            ),
            (
                SAVE,
                json!({"email": "a@example.org", "name": long(MAX_NAME + 1)}),
                "name",
            ),
            (REMOVE, json!({}), "email"),
            (
                REMOVE,
                json!({"email": "a@example.org\r\nBcc: b@example.org"}),
                "email",
            ),
        ] {
            assert_eq!(
                plan(tool, &args),
                Err(ToolRefusal::Argument(named)),
                "{tool}: {args}"
            );
        }
    }

    #[test]
    fn an_unknown_key_is_refused() {
        assert_eq!(
            plan(CONTACTS, &json!({"query": "a", "account": "m1"})),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            plan(
                SAVE,
                &json!({"email": "a@example.org", "bcc": "b@example.org"})
            ),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(
            plan(REMOVE, &json!({"email": "a@example.org", "name": "A"})),
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn a_private_window_or_the_feature_off_refuses_first() {
        let args = json!({"query": "ann", "email": "ann@example.org"});
        for tool in [CONTACTS, SAVE, REMOVE] {
            assert_eq!(
                check(true, true, tool, &args),
                Err(ToolRefusal::Private),
                "{tool}"
            );
            assert_eq!(
                check(false, false, tool, &args),
                Err(ToolRefusal::Disabled),
                "{tool}"
            );
        }
        assert!(check(false, true, REMOVE, &json!({"email": "ann@example.org"})).is_ok());
    }

    #[test]
    fn the_classes_are_read_private_for_search_and_change_for_the_rest() {
        let specs = tool_specs();
        let risk = |name: &str| {
            specs
                .iter()
                .find(|spec| spec.def.name == name)
                .map(|spec| spec.risk)
        };
        assert_eq!(risk(CONTACTS), Some(Risk::ReadPrivate));
        assert_eq!(risk(SAVE), Some(Risk::Change));
        assert_eq!(risk(REMOVE), Some(Risk::Change));
    }

    #[test]
    fn contacts_are_one_short_line_each() {
        assert_eq!(contact_lines(&[]), NONE_FOUND);
        let found = vec![
            MailContactV1 {
                name: Some("Ann\nBcc: x".to_owned()),
                email: "ann@example.org".to_owned(),
            },
            MailContactV1 {
                name: None,
                email: "bob@example.org".to_owned(),
            },
        ];
        assert_eq!(
            contact_lines(&found),
            "Ann Bcc: x <ann@example.org>\nbob@example.org"
        );
    }
}
