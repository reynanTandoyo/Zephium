//! Mail drafts for Ask Zephium and outside apps (T-1354): `mail_drafts` lists
//! the newest 20 of the Drafts folder, `mail_draft_read` reads one,
//! `mail_draft_change` saves it again with only what is given changed, and
//! `mail_draft_delete` moves it to Trash, so that Undo brings it back. A ref
//! outside the Drafts folder is refused. A draft saved again has a new number,
//! so a call with the old one is refused (`docs/fork-ai-tools.md`).

use serde_json::{json, Value};
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    cut, only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec, MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::undo::{MovedMail, UndoAction};

use super::common::{join_bounded, one_line, spec};
use super::mail_read::{id_text_ok, mail_gate, parse_ref, refusal_of};
use crate::mail::ask_drafts::{ask_change_draft, ask_load_draft, AskDraft, AskDraftChange};
use crate::mail::ask_tools::{ask_account, ask_folders, ask_organize, ask_recent};
use crate::mail::AskOrg;

const LIST: &str = "mail_drafts";
const READ: &str = "mail_draft_read";
const CHANGE: &str = "mail_draft_change";
const DELETE: &str = "mail_draft_delete";
const MAX_LIST: usize = 20;
const MAX_ACCOUNT: usize = 64;
const MAX_FOLDER: usize = 256;
const MAX_RECIPIENTS: usize = 20;
const MAX_ADDRESS: usize = 254;
const MAX_SUBJECT: usize = 200;
const MAX_BODY_CHARS: usize = 20_000;
const ENCRYPTED: &str =
    "This draft is encrypted or signed, so open it in Mail. Nothing was changed.";
const CUT: &str = "This draft is too long to be saved again whole. Nothing was changed.";
const HIDDEN: &str = "This draft has Bcc recipients that a change would lose, so change it in Mail. Nothing was changed.";
const PICTURES: &str = "This draft has pictures inside its text that would be lost. Give a new body, or change it in Mail. Nothing was changed.";
const NO_ID: &str = "This draft cannot be replaced. Nothing was changed.";

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "mail_look",
        action: "drafts",
        inner: "mail_drafts",
        outside: true,
    },
    Row {
        group: "mail_look",
        action: "read_draft",
        inner: "mail_draft_read",
        outside: true,
    },
    Row {
        group: "mail_write",
        action: "change_draft",
        inner: "mail_draft_change",
        outside: true,
    },
    Row {
        group: "mail_write",
        action: "delete_draft",
        inner: "mail_draft_delete",
        outside: true,
    },
];

pub(crate) struct MailDraftsTools {
    app: tauri::AppHandle,
}

impl MailDraftsTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// What a checked call does.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Plan {
    List(Option<String>),
    Read(MailRefV1),
    Change(MailRefV1, AskDraftChange),
    Delete(MailRefV1),
}

fn present<'a>(args: &'a Value, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|value| !value.is_null())
}

/// A plain address: nothing that could add a second one or a display name.
fn address_ok(address: &str) -> bool {
    address.chars().count() <= MAX_ADDRESS
        && !address
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || "<>,;\"()\\[]:".contains(ch))
        && zephium_mail::model::email_ok(address)
}

fn addresses(args: &Value, key: &'static str) -> Result<Option<Vec<String>>, ToolRefusal> {
    let Some(value) = present(args, key) else {
        return Ok(None);
    };
    value
        .as_array()
        .filter(|list| list.len() <= MAX_RECIPIENTS)
        .ok_or(ToolRefusal::Argument(key))?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::trim)
                .filter(|address| address_ok(address))
                .map(str::to_owned)
                .ok_or(ToolRefusal::Argument(key))
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

/// Text of at most `max` characters; `lines` allows line breaks and tabs.
fn text_arg(
    args: &Value,
    key: &'static str,
    max: usize,
    lines: bool,
) -> Result<Option<String>, ToolRefusal> {
    let Some(value) = present(args, key) else {
        return Ok(None);
    };
    value
        .as_str()
        .filter(|text| text.chars().count() <= max)
        .filter(|text| {
            !text
                .chars()
                .any(|ch| ch.is_control() && !(lines && matches!(ch, '\n' | '\r' | '\t')))
        })
        .map(|text| Some(text.to_owned()))
        .ok_or(ToolRefusal::Argument(key))
}

fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    let allowed: &[&str] = match tool {
        LIST => &["account"],
        READ | DELETE => &["ref"],
        CHANGE => &["ref", "to", "cc", "subject", "body"],
        _ => return Err(ToolRefusal::Invalid),
    };
    if !args.is_null() && !only_keys(args, allowed) {
        return Err(ToolRefusal::Invalid);
    }
    if tool == LIST {
        let account = text_arg(args, "account", MAX_ACCOUNT, false)?;
        if account
            .as_deref()
            .is_some_and(|id| !id_text_ok(id, MAX_ACCOUNT))
        {
            return Err(ToolRefusal::Argument("account"));
        }
        return Ok(Plan::List(account));
    }
    let reference = parse_ref(present(args, "ref").ok_or(ToolRefusal::Argument("ref"))?)?;
    Ok(match tool {
        READ => Plan::Read(reference),
        DELETE => Plan::Delete(reference),
        _ => {
            let change = AskDraftChange {
                to: addresses(args, "to")?,
                cc: addresses(args, "cc")?,
                subject: text_arg(args, "subject", MAX_SUBJECT, false)?,
                body: text_arg(args, "body", MAX_BODY_CHARS, true)?,
            };
            if change == AskDraftChange::default() {
                return Err(ToolRefusal::Invalid);
            }
            Plan::Change(reference, change)
        }
    })
}

/// Gates first, then the arguments.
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

/// The Drafts folder of an account, from the saved folder list.
async fn drafts_folder(account: &str) -> Result<String, ToolRefusal> {
    ask_folders(account)
        .await
        .map_err(refusal_of)?
        .into_iter()
        .find(|folder| folder.role == Some("drafts"))
        .map(|folder| folder.path)
        .ok_or(ToolRefusal::NotFound)
}

/// Refuses a ref that is not in the Drafts folder.
pub(super) async fn in_drafts(reference: &MailRefV1) -> Result<(), ToolRefusal> {
    if drafts_folder(&reference.account).await? == reference.folder {
        Ok(())
    } else {
        Err(ToolRefusal::Argument("ref"))
    }
}

async fn load(reference: &MailRefV1) -> Result<AskDraft, ToolRefusal> {
    in_drafts(reference).await?;
    ask_load_draft(&reference.account, &reference.folder, reference.uid)
        .await
        .map_err(refusal_of)
}

/// Why this change of `draft` would lose something, or `None`.
pub(super) fn blocker(draft: &AskDraft, change: &AskDraftChange) -> Option<&'static str> {
    let body = &draft.body;
    if body.security.is_some() {
        Some(ENCRYPTED)
    } else if body.truncated {
        Some(CUT)
    } else if draft.bcc.is_some() {
        Some(HIDDEN)
    } else if change.body.is_none()
        && body.html.is_some()
        && body
            .attachments
            .iter()
            .any(|file| file.content_id.is_some())
    {
        Some(PICTURES)
    } else if body.header.message_id.is_none() {
        Some(NO_ID)
    } else {
        None
    }
}

fn emails<'a>(list: impl Iterator<Item = &'a str>) -> String {
    one_line(&list.collect::<Vec<_>>().join(", "), 1_000)
}

/// The card of a change (the draft as it will be) or of a delete.
fn card(draft: &AskDraft, change: Option<&AskDraftChange>) -> ToolPreview {
    let header = &draft.body.header;
    let none = AskDraftChange::default();
    let new = change.unwrap_or(&none);
    let to = new.to.as_ref().map_or_else(
        || emails(header.to.iter().map(|a| a.email.as_str())),
        |list| emails(list.iter().map(String::as_str)),
    );
    let cc = new.cc.as_ref().map_or_else(
        || emails(header.cc.iter().map(|a| a.email.as_str())),
        |list| emails(list.iter().map(String::as_str)),
    );
    let files = emails(draft.body.attachments.iter().map(|f| f.filename.as_str()));
    let mut rows = vec![
        ("From".to_owned(), one_line(&draft.from, MAX_ADDRESS)),
        ("To".to_owned(), to),
        ("Cc".to_owned(), cc),
        (
            "Bcc".to_owned(),
            one_line(draft.bcc.as_deref().unwrap_or(""), 1_000),
        ),
        (
            "Subject".to_owned(),
            one_line(
                new.subject.as_deref().unwrap_or(&header.subject),
                MAX_SUBJECT,
            ),
        ),
        ("Attachments".to_owned(), files),
    ];
    let mut items = 1;
    if let Some(answer) = change.and_then(|change| blocker(draft, change)) {
        rows.push(("Refused".to_owned(), answer.to_owned()));
        items = 0;
    } else if new.body.is_some() && draft.body.html.is_some() {
        rows.push(("Formatting".to_owned(), "Removed".to_owned()));
    }
    ToolPreview {
        label: if change.is_some() {
            "Change a draft"
        } else {
            "Delete a draft"
        }
        .to_owned(),
        rows,
        body: new.body.clone(),
        items,
    }
}

fn read_text(draft: &AskDraft) -> String {
    let header = &draft.body.header;
    let text = if draft.body.security.is_some() {
        "(encrypted or signed: open it in Mail)"
    } else {
        draft.body.text.as_deref().unwrap_or("")
    };
    let out = format!(
        "To: {}\nCc: {}\nBcc: {}\nSubject: {}\nAttachments: {}\n\n{text}",
        emails(header.to.iter().map(|a| a.email.as_str())),
        emails(header.cc.iter().map(|a| a.email.as_str())),
        one_line(draft.bcc.as_deref().unwrap_or(""), 1_000),
        one_line(&header.subject, MAX_SUBJECT),
        emails(draft.body.attachments.iter().map(|f| f.filename.as_str())),
    );
    cut(&out, MAX_RESULT_BYTES)
}

async fn list(account: Option<&str>) -> Result<String, ToolRefusal> {
    let (account, _) = ask_account(account).await.map_err(refusal_of)?;
    let folder = drafts_folder(&account).await?;
    let recent = ask_recent(&account, &folder, None, MAX_LIST, false)
        .await
        .map_err(refusal_of)?;
    let mut lines: Vec<String> = recent
        .headers
        .iter()
        .map(|header| {
            let date = header
                .date
                .and_then(|s| zephium_calendar::jiff::Timestamp::from_second(s).ok())
                .map_or_else(String::new, |at| {
                    at.strftime("%Y-%m-%d %H:%M UTC").to_string()
                });
            format!(
                "{}|{}|{} | {} | {date}",
                header.account,
                header.folder,
                header.uid,
                one_line(&header.subject, 100),
            )
        })
        .collect();
    if lines.is_empty() {
        lines.push("No drafts.".to_owned());
    }
    if recent.from_cache {
        lines.push("These are from saved mail and may be out of date.".to_owned());
    }
    Ok(join_bounded(&lines))
}

async fn run_plan(app: &tauri::AppHandle, plan: Plan) -> Result<ToolOutput, ToolRefusal> {
    let done = |content: String| ToolOutput {
        content,
        undo: None,
    };
    Ok(match plan {
        Plan::List(account) => done(list(account.as_deref()).await?),
        Plan::Read(reference) => done(read_text(&load(&reference).await?)),
        Plan::Change(reference, change) => {
            in_drafts(&reference).await?;
            let asked = change.clone();
            let mut answer = None;
            let saved = ask_change_draft(
                &reference.account,
                &reference.folder,
                reference.uid,
                change,
                |draft| {
                    answer = blocker(draft, &asked);
                    answer.is_some()
                },
            )
            .await
            .map_err(refusal_of)?;
            done(if saved {
                "Done: the draft was saved. It has a new number; list the drafts again.".to_owned()
            } else {
                answer.unwrap_or(NO_ID).to_owned()
            })
        }
        Plan::Delete(reference) => {
            in_drafts(&reference).await?;
            // A draft that is gone since the card is refused here.
            load(&reference).await?;
            let moved = ask_organize(
                app,
                &reference.account,
                &reference.folder,
                &[reference.uid],
                &AskOrg::Trash,
            )
            .await
            .map_err(refusal_of)?;
            ToolOutput {
                content: "Done: the draft was moved to Trash.".to_owned(),
                undo: moved
                    .filter(|(_, places)| !places.is_empty())
                    .map(|(to, places)| UndoAction::MovedMail {
                        moves: vec![MovedMail {
                            account: reference.account,
                            from: reference.folder,
                            to,
                            places,
                        }],
                    }),
            }
        }
    })
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let message = json!({
        "type": "object",
        "properties": {
            "account": {"type": "string", "maxLength": MAX_ACCOUNT},
            "folder": {"type": "string", "maxLength": MAX_FOLDER},
            "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
        },
        "required": ["account", "folder", "uid"],
        "additionalProperties": false
    });
    let addresses = json!({
        "type": "array", "maxItems": MAX_RECIPIENTS,
        "items": {"type": "string", "maxLength": MAX_ADDRESS}
    });
    vec![
        spec(
            LIST,
            "List the newest 20 drafts.",
            json!({"account": {"type": "string", "maxLength": MAX_ACCOUNT}}),
            &[],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            READ,
            "Read one draft, with a ref from mail_drafts.",
            json!({"ref": message}),
            &["ref"],
            Source::Mail,
            Risk::ReadPrivate,
        ),
        spec(
            CHANGE,
            "Change a draft; only what is given changes, body replaces the whole text. Nothing is sent.",
            json!({
                "ref": message,
                "to": addresses,
                "cc": addresses,
                "subject": {"type": "string", "maxLength": MAX_SUBJECT},
                "body": {"type": "string", "maxLength": MAX_BODY_CHARS}
            }),
            &["ref"],
            Source::Mail,
            Risk::Change,
        ),
        spec(
            DELETE,
            "Move a draft to Trash.",
            json!({"ref": message}),
            &["ref"],
            Source::Mail,
            Risk::Change,
        ),
    ]
}

impl AppTools for MailDraftsTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let look = |label: &str| ToolPreview {
                label: label.to_owned(),
                ..ToolPreview::default()
            };
            Ok(match live_check(request)? {
                Plan::List(_) => look("List your drafts"),
                Plan::Read(reference) => {
                    in_drafts(&reference).await?;
                    look("Read a draft")
                }
                Plan::Change(reference, change) => card(&load(&reference).await?, Some(&change)),
                Plan::Delete(reference) => card(&load(&reference).await?, None),
            })
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let plan = live_check(request)?;
            run_plan(&self.app, plan).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference() -> Value {
        json!({"account": "m1", "folder": "Drafts", "uid": 4})
    }

    #[test]
    fn gates_come_first() {
        assert_eq!(
            check(true, true, LIST, &json!({})),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            check(false, false, DELETE, &json!({})),
            Err(ToolRefusal::Disabled)
        );
    }

    #[test]
    fn a_good_call_gives_its_plan() {
        assert_eq!(plan(LIST, &json!({})), Ok(Plan::List(None)));
        let Ok(Plan::Change(found, change)) =
            plan(CHANGE, &json!({"ref": reference(), "subject": "New"}))
        else {
            panic!("a change");
        };
        assert_eq!(found.uid, 4);
        assert_eq!(change.subject.as_deref(), Some("New"));
        assert_eq!((change.to, change.body), (None, None));
    }

    #[test]
    fn a_missing_wrong_or_long_argument_is_refused() {
        let with = |key: &str, value: Value| {
            let mut args = json!({"ref": reference()});
            args[key] = value;
            args
        };
        for (tool, args, refusal) in [
            (READ, json!({}), ToolRefusal::Argument("ref")),
            (DELETE, with("bcc", json!([])), ToolRefusal::Invalid),
            (CHANGE, json!({"ref": reference()}), ToolRefusal::Invalid),
            (
                CHANGE,
                with("to", json!(["Ann <a@x.org>"])),
                ToolRefusal::Argument("to"),
            ),
            (
                CHANGE,
                with("cc", json!(vec!["a@x.org"; 21])),
                ToolRefusal::Argument("cc"),
            ),
            (
                CHANGE,
                with("subject", json!("a\nb")),
                ToolRefusal::Argument("subject"),
            ),
            (
                CHANGE,
                with("body", json!("a".repeat(MAX_BODY_CHARS + 1))),
                ToolRefusal::Argument("body"),
            ),
            (
                LIST,
                json!({"account": 3}),
                ToolRefusal::Argument("account"),
            ),
        ] {
            assert_eq!(plan(tool, &args), Err(refusal), "{tool} {args}");
        }
    }

    #[test]
    fn only_the_two_changing_tools_are_changes() {
        for tool in tool_specs() {
            let change = [CHANGE, DELETE].contains(&tool.def.name.as_str());
            assert_eq!(tool.risk == Risk::Change, change, "{}", tool.def.name);
        }
    }
}
