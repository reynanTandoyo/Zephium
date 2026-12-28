//! Tools for mail filter rules (`docs/fork-ai-tools.md`): `mail_rules` lists
//! them with a version per account; `mail_rule_add`, `mail_rule_change` and
//! `mail_rule_delete` replace one account's list and are refused when it changed
//! since that version was read. A wrong rule moves mail for weeks, so the three
//! are `Destructive`: the person is always asked and the card shows the old and
//! the new rule in words. A rule can only move, mark read or flag; there is no
//! way to make one that forwards or deletes.

use serde_json::{json, Value};
use zephium_mail::rules::{Rule, RuleAction, RuleField, MAX_NEEDLE_BYTES};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, uint_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal,
    ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{join_bounded, no_arguments, one_line, spec};
use super::mail_read::{id_text_ok, mail_gate, refusal_of};
use crate::mail::ask_rules::{ask_read_rules, ask_replace_rules, rules_version};
use crate::mail::ask_tools::{ask_account_label, ask_accounts, ask_folders};

const LIST: &str = "mail_rules";
const ADD: &str = "mail_rule_add";
const CHANGE: &str = "mail_rule_change";
const DELETE: &str = "mail_rule_delete";
const MAX_ACCOUNT: usize = 64;
const MAX_FOLDER: usize = 256;
const MAX_VERSION: usize = 16;
const CHANGED: &str =
    "The rules changed since they were read, so nothing was changed. Call mail_rules again.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_look",
        action: "rules",
        inner: LIST,
        outside: true,
    },
    Row {
        group: "mail_delete",
        action: "rule_add",
        inner: ADD,
        outside: true,
    },
    Row {
        group: "mail_delete",
        action: "rule_change",
        inner: CHANGE,
        outside: true,
    },
    Row {
        group: "mail_delete",
        action: "rule_delete",
        inner: DELETE,
        outside: true,
    },
];

pub(crate) struct MailRulesTools {
    app: tauri::AppHandle,
}

impl MailRulesTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// The parts of a rule a call names; `None` keeps the old value.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Fields {
    field: Option<RuleField>,
    contains: Option<String>,
    action: Option<RuleAction>,
    folder: Option<String>,
    enabled: Option<bool>,
}

/// What a write does to one account's list. `number` counts from 1.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Edit {
    Add(Rule),
    Change(usize, Fields),
    Delete(usize),
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Plan {
    List,
    Write {
        account: String,
        version: String,
        edit: Edit,
    },
}

fn text(args: &Value, key: &'static str, max: usize) -> Result<Option<String>, ToolRefusal> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => str_arg(args, key, max)
            .filter(|value| id_text_ok(value, max))
            .map(Some)
            .ok_or(ToolRefusal::Argument(key)),
    }
}

fn fields(args: &Value) -> Result<Fields, ToolRefusal> {
    let field = match text(args, "field", 16)?.as_deref() {
        None => None,
        Some("from") => Some(RuleField::From),
        Some("to") => Some(RuleField::To),
        Some("subject") => Some(RuleField::Subject),
        Some(_) => return Err(ToolRefusal::Argument("field")),
    };
    let action = match text(args, "action", 16)?.as_deref() {
        None => None,
        Some("move") => Some(RuleAction::Move),
        Some("mark_read") => Some(RuleAction::MarkRead),
        Some("flag") => Some(RuleAction::Flag),
        Some(_) => return Err(ToolRefusal::Argument("action")),
    };
    // The limit of a rule is in bytes, not characters.
    let contains = text(args, "contains", MAX_NEEDLE_BYTES)?;
    let folder = text(args, "folder", MAX_FOLDER)?;
    let enabled = match args.get("enabled") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(on)) => Some(*on),
        Some(_) => return Err(ToolRefusal::Argument("enabled")),
    };
    Ok(Fields {
        field,
        contains,
        action,
        folder,
        enabled,
    })
}

/// A folder belongs to a move and to nothing else.
fn folder_fits(action: RuleAction, folder: Option<&str>) -> Result<(), ToolRefusal> {
    if (action == RuleAction::Move) == folder.is_some() {
        Ok(())
    } else {
        Err(ToolRefusal::Argument("folder"))
    }
}

/// The checked plan of `tool`, or why it is refused. No gate, no store.
fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        LIST if no_arguments(args) => return Ok(Plan::List),
        ADD => &[
            "account", "version", "field", "contains", "action", "folder", "enabled",
        ],
        CHANGE => &[
            "account", "version", "number", "field", "contains", "action", "folder", "enabled",
        ],
        DELETE => &["account", "version", "number"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    let account = text(args, "account", MAX_ACCOUNT)?.ok_or(ToolRefusal::Argument("account"))?;
    let version = text(args, "version", MAX_VERSION)?.ok_or(ToolRefusal::Argument("version"))?;
    let number = || {
        uint_arg(args, "number", 1, 1_000)
            .and_then(|number| usize::try_from(number).ok())
            .ok_or(ToolRefusal::Argument("number"))
    };
    let edit = match tool {
        DELETE => Edit::Delete(number()?),
        ADD => {
            let given = fields(args)?;
            let action = given.action.ok_or(ToolRefusal::Argument("action"))?;
            folder_fits(action, given.folder.as_deref())?;
            Edit::Add(Rule {
                field: given.field.ok_or(ToolRefusal::Argument("field"))?,
                contains: given.contains.ok_or(ToolRefusal::Argument("contains"))?,
                action,
                folder: given.folder,
                enabled: given.enabled.unwrap_or(true),
            })
        }
        _ => {
            let number = number()?;
            let given = fields(args)?;
            if given == Fields::default() {
                return Err(ToolRefusal::Invalid);
            }
            Edit::Change(number, given)
        }
    };
    Ok(Plan::Write {
        account,
        version,
        edit,
    })
}

/// A new rule list with the changed rule before and after.
type Applied = (Vec<Rule>, Option<Rule>, Option<Rule>);

/// The list after `edit`, with the rule before and after it.
fn apply(list: &[Rule], edit: &Edit) -> Result<Applied, ToolRefusal> {
    let mut new = list.to_vec();
    let index = |number: usize| {
        number
            .checked_sub(1)
            .filter(|index| *index < list.len())
            .ok_or(ToolRefusal::Argument("number"))
    };
    let (old, after) = match edit {
        Edit::Add(rule) => {
            new.push(rule.clone());
            (None, Some(rule.clone()))
        }
        Edit::Delete(number) => (Some(new.remove(index(*number)?)), None),
        Edit::Change(number, given) => {
            let at = index(*number)?;
            let old = list[at].clone();
            let mut rule = old.clone();
            rule.field = given.field.unwrap_or(rule.field);
            rule.contains = given.contains.clone().unwrap_or(rule.contains);
            rule.action = given.action.unwrap_or(rule.action);
            rule.enabled = given.enabled.unwrap_or(rule.enabled);
            if given.folder.is_some() {
                rule.folder.clone_from(&given.folder);
            } else if rule.action != RuleAction::Move {
                rule.folder = None;
            }
            folder_fits(rule.action, rule.folder.as_deref())?;
            new[at] = rule.clone();
            (Some(old), Some(rule))
        }
    };
    zephium_mail::rules::validate_rules(&new).map_err(|error| match error {
        zephium_mail::MailError::TooLarge => ToolRefusal::TooLarge,
        _ => ToolRefusal::Invalid,
    })?;
    Ok((new, old, after))
}

fn words(rule: &Rule) -> String {
    let field = match rule.field {
        RuleField::From => "the sender",
        RuleField::To => "a recipient",
        RuleField::Subject => "the subject",
    };
    let action = match rule.action {
        RuleAction::Move => format!(
            "move to \"{}\"",
            one_line(rule.folder.as_deref().unwrap_or(""), 100)
        ),
        RuleAction::MarkRead => "mark as read".to_owned(),
        RuleAction::Flag => "flag".to_owned(),
    };
    let state = if rule.enabled { "On" } else { "Off" };
    format!(
        "{state}: if {field} contains \"{}\", {action}",
        one_line(&rule.contains, MAX_NEEDLE_BYTES)
    )
}

/// The head line of an account and its numbered rules.
fn account_lines(id: &str, email: &str, list: &[Rule]) -> Vec<String> {
    let mut lines = vec![format!(
        "account {}, {}, version {}",
        one_line(id, MAX_ACCOUNT),
        one_line(email, 200),
        rules_version(list)
    )];
    if list.is_empty() {
        lines.push("no rules".to_owned());
    }
    lines.extend(
        list.iter()
            .enumerate()
            .map(|(index, rule)| format!("{}. {}", index + 1, words(rule))),
    );
    lines
}

async fn list_all() -> Result<String, ToolRefusal> {
    let mut lines = Vec::new();
    for (id, email) in ask_accounts().await.map_err(refusal_of)? {
        let list = ask_read_rules(&id).await.map_err(refusal_of)?;
        lines.extend(account_lines(&id, &email, &list));
    }
    Ok(join_bounded(&lines))
}

/// The stored list, edited, or `None` when it is no longer the one `version`
/// names. A move must name a folder of the account, or the rule would do nothing.
async fn prepare(
    account: &str,
    version: &str,
    edit: &Edit,
) -> Result<Option<(Vec<Rule>, Option<Rule>, Option<Rule>)>, ToolRefusal> {
    let list = ask_read_rules(account).await.map_err(refusal_of)?;
    if rules_version(&list) != version {
        return Ok(None);
    }
    let edited = apply(&list, edit)?;
    // A kept folder is the person's own choice; only a named one is checked.
    let named = match edit {
        Edit::Add(rule) => rule.folder.as_deref(),
        Edit::Change(_, given) => given.folder.as_deref(),
        Edit::Delete(_) => None,
    };
    if let Some(folder) = named {
        let folders = ask_folders(account).await.map_err(refusal_of)?;
        if folders.iter().all(|known| known.path != folder) {
            return Err(ToolRefusal::Argument("folder"));
        }
    }
    Ok(Some(edited))
}

fn label(edit: &Edit) -> &'static str {
    match edit {
        Edit::Add(_) => "Add a mail rule",
        Edit::Change(..) => "Change a mail rule",
        Edit::Delete(_) => "Delete a mail rule",
    }
}

fn card(edit: &Edit, account: &str, old: Option<&Rule>, new: Option<&Rule>) -> ToolPreview {
    let shown = |rule: Option<&Rule>| rule.map_or_else(|| "none".to_owned(), words);
    ToolPreview {
        label: label(edit).to_owned(),
        rows: vec![
            ("Account".to_owned(), one_line(account, 100)),
            ("Old rule".to_owned(), shown(old)),
            ("New rule".to_owned(), shown(new)),
        ],
        body: None,
        items: 1,
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let account = json!({"type": "string", "maxLength": MAX_ACCOUNT});
    let version = json!({"type": "string", "maxLength": MAX_VERSION});
    let number = json!({"type": "integer", "minimum": 1, "maximum": 1_000});
    let field = json!({"type": "string", "enum": ["from", "to", "subject"]});
    let contains = json!({"type": "string", "maxLength": MAX_NEEDLE_BYTES});
    let action = json!({"type": "string", "enum": ["move", "mark_read", "flag"]});
    let folder = json!({"type": "string", "maxLength": MAX_FOLDER});
    let enabled = json!({"type": "boolean"});
    vec![
        spec(
            LIST,
            "List the mail filter rules of every account, numbered, with each account's version.",
            json!({}),
            &[],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            ADD,
            "Add a filter rule for new Inbox mail. version is from mail_rules; folder only for move.",
            json!({"account": account, "version": version, "field": field,
                "contains": contains, "action": action, "folder": folder, "enabled": enabled}),
            &["account", "version", "field", "contains", "action"],
            Source::Mail,
            Risk::Destructive,
        ),
        spec(
            CHANGE,
            "Change one filter rule. Give only what changes.",
            json!({"account": account, "version": version, "number": number, "field": field,
                "contains": contains, "action": action, "folder": folder, "enabled": enabled}),
            &["account", "version", "number"],
            Source::Mail,
            Risk::Destructive,
        ),
        spec(
            DELETE,
            "Delete one filter rule.",
            json!({"account": account, "version": version, "number": number}),
            &["account", "version", "number"],
            Source::Mail,
            Risk::Destructive,
        ),
    ]
}

/// Gates first, then the arguments; shared by the preview and the run.
fn check(private: bool, enabled: bool, tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    mail_gate(private, enabled)?;
    plan(tool, args)
}

fn live_check(request: &ToolRequest) -> Result<Plan, ToolRefusal> {
    check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        &request.name,
        &request.args,
    )
}

impl AppTools for MailRulesTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let Plan::Write {
                account,
                version,
                edit,
            } = live_check(request)?
            else {
                return Ok(ToolPreview {
                    label: "List mail rules".to_owned(),
                    ..ToolPreview::default()
                });
            };
            let (_, old, new) = prepare(&account, &version, &edit)
                .await?
                .ok_or(ToolRefusal::Argument("version"))?;
            let name = ask_account_label(&account).await.map_err(refusal_of)?;
            Ok(card(&edit, &name, old.as_ref(), new.as_ref()))
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let content = match live_check(request)? {
                Plan::List => list_all().await?,
                Plan::Write {
                    account,
                    version,
                    edit,
                } => {
                    let saved = match prepare(&account, &version, &edit).await? {
                        Some((list, _, _)) => ask_replace_rules(&account, &version, list)
                            .await
                            .map_err(refusal_of)?,
                        None => false,
                    };
                    if saved {
                        crate::announce_mail_list(&self.app, "rules");
                        "Done: the rules were saved.".to_owned()
                    } else {
                        CHANGED.to_owned()
                    }
                }
            };
            Ok(ToolOutput {
                content,
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(action: RuleAction, folder: Option<&str>) -> Rule {
        Rule {
            field: RuleField::From,
            contains: "shop".to_owned(),
            action,
            folder: folder.map(str::to_owned),
            enabled: true,
        }
    }

    fn add() -> Value {
        json!({"account": "m1", "version": "v", "field": "from",
            "contains": "shop", "action": "flag"})
    }

    #[test]
    fn gates_come_first() {
        assert_eq!(
            check(true, true, ADD, &json!({})),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            check(false, false, LIST, &json!({})),
            Err(ToolRefusal::Disabled)
        );
    }

    #[test]
    fn missing_wrong_and_long_arguments_are_named() {
        for key in ["account", "version", "field", "contains", "action"] {
            let mut args = add();
            args.as_object_mut().expect("object").remove(key);
            assert_eq!(plan(ADD, &args), Err(ToolRefusal::Argument(key)), "{key}");
        }
        let long = "x".repeat(MAX_FOLDER + 1);
        for (key, value) in [
            ("account", json!(long)),
            ("version", json!(long)),
            ("field", json!("body")),
            ("contains", json!(long)),
            ("action", json!("forward")),
            ("action", json!("delete")),
            ("folder", json!("Bills")),
            ("enabled", json!("yes")),
        ] {
            let mut args = add();
            args[key] = value;
            assert_eq!(plan(ADD, &args), Err(ToolRefusal::Argument(key)), "{key}");
        }
        assert_eq!(
            plan(
                DELETE,
                &json!({"account": "m1", "version": "v", "number": 0})
            ),
            Err(ToolRefusal::Argument("number"))
        );
        assert_eq!(
            plan(
                CHANGE,
                &json!({"account": "m1", "version": "v", "number": 1})
            ),
            Err(ToolRefusal::Invalid)
        );
        assert_eq!(plan(LIST, &json!({"a": 1})), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn a_good_call_gives_its_plan() {
        assert_eq!(plan(LIST, &json!({})), Ok(Plan::List));
        assert_eq!(
            plan(ADD, &add()),
            Ok(Plan::Write {
                account: "m1".to_owned(),
                version: "v".to_owned(),
                edit: Edit::Add(rule(RuleAction::Flag, None)),
            })
        );
    }

    #[test]
    fn edits_work_on_the_whole_list() {
        let list = [rule(RuleAction::Move, Some("Bills"))];
        let to_flag = Edit::Change(
            1,
            Fields {
                action: Some(RuleAction::Flag),
                ..Fields::default()
            },
        );
        let (new, old, after) = apply(&list, &to_flag).expect("a change");
        assert_eq!(new, [rule(RuleAction::Flag, None)]);
        assert_eq!(old.as_ref(), Some(&list[0]));
        assert_eq!(after.as_ref(), Some(&new[0]));
        assert_eq!(apply(&list, &Edit::Delete(1)).expect("a delete").0, []);
        assert_eq!(
            apply(&list, &Edit::Delete(2)),
            Err(ToolRefusal::Argument("number"))
        );
    }

    #[test]
    fn the_card_shows_both_rules_in_words() {
        let old = rule(RuleAction::Move, Some("Bills"));
        let shown = card(&Edit::Delete(1), "Work", Some(&old), None);
        assert_eq!(
            shown.rows[1].1,
            "On: if the sender contains \"shop\", move to \"Bills\""
        );
        assert_eq!(shown.rows[2].1, "none");
        assert_eq!(shown.items, 1);
    }

    #[test]
    fn the_version_changes_with_the_list() {
        let one = [rule(RuleAction::Flag, None)];
        assert_eq!(rules_version(&one), rules_version(&one));
        assert_ne!(rules_version(&one), rules_version(&[]));
    }

    #[test]
    fn every_write_always_asks() {
        for spec in tool_specs() {
            assert_eq!(spec.risk == Risk::Destructive, spec.def.name != LIST);
        }
    }
}
