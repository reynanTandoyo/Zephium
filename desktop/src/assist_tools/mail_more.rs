//! Taking a Gmail label off for Ask Zephium and outside apps: `mail_unlabel`
//! (T-1353, `docs/fork-ai-tools.md`). The messages are listed in the label's
//! folder and move to All Mail, so nothing is deleted. Gmail accounts only, and
//! only folders without a role. Adding a label is `mail_copy`.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{add_mail_change, MailChange, MovedMail};

use super::common::{one_line, spec};
use super::mail_read::{id_text_ok, mail_gate, parse_ref, refusal_of};
use crate::mail::MailErrorV1;
use crate::mcp_server::tools::mail::{in_parts, PART};

const UNLABEL: &str = "mail_unlabel";
/// Most messages one call names.
const MAX_REFS: usize = 500;
const MAX_FOLDER: usize = 256;
/// The answer for an account that cannot do it.
const NOT_GMAIL: &str = "Nothing was changed: a label can only be taken off in a Gmail account whose All Mail folder is shown to mail programs.";

pub(super) const ROWS: &[Row] = &[Row {
    group: "mail_sort",
    action: "unlabel",
    inner: "mail_unlabel",
    outside: true,
}];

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
    vec![spec(
        UNLABEL,
        "Take a Gmail label off up to 500 emails listed in that label's folder. They stay in All Mail.",
        json!({"refs": refs, "label": {"type": "string", "maxLength": MAX_FOLDER}}),
        &["refs", "label"],
        Source::Mail,
        Risk::Change,
    )]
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
        Box::pin(async move { Ok(preview_of(&live_check(&request.name, &request.args)?)) })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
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
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].risk, Risk::Change);
        assert_eq!(specs[0].def.schema["additionalProperties"], json!(false));
        assert!(ROWS
            .iter()
            .any(|row| row.inner == UNLABEL && row.group == "mail_sort" && row.outside));
    }
}
