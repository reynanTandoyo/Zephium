//! Mail writing tools (T-1083, T-1336): `mail_draft`, `mail_reply` and
//! `mail_forward` save a draft; `mail_send` leaves the computer, so the person
//! approves the exact message first. Outside AI apps and Ask Zephium both offer
//! these tools from this file, so each name is offered once. Every message is
//! built by `ask_compose`, the same way for the card and for the run. No Bcc and
//! no attachment argument exists; a forward takes the original's files along
//! unless `with_attachments` is false. Mail text is untrusted data, and nothing here
//! logs an address, a subject or a text.

#![cfg(feature = "work-product")]

use serde_json::{json, Value};
use zephium_core::work::model::WorkModelTool;
use zephium_ipc::page_assist::{MailRefV1, MailScopeV1};
use zephium_mail::model::{Address, Draft};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use crate::mail::ask_files::{ask_fetch_files, ask_file_list, files_row};
use crate::mail::ask_tools::{
    ask_accounts, ask_compose, ask_save_draft, ask_send_draft, AskCompose,
};
use crate::mail::MailErrorV1;

const DRAFT: &str = "mail_draft";
const REPLY: &str = "mail_reply";
const FORWARD: &str = "mail_forward";
const SEND: &str = "mail_send";
/// Most recipients, To and Cc together.
const MAX_RECIPIENTS: usize = 20;
const MAX_ADDRESS: usize = 254;
const MAX_SUBJECT: usize = 200;
const MAX_BODY_CHARS: usize = 20_000;
const MAX_REF_ACCOUNT: usize = 64;
const MAX_REF_FOLDER: usize = 256;
/// Most characters of the original subject on the card.
const ORIGINAL_SUBJECT_CHARS: usize = 120;

pub(crate) const ROWS: &[Row] = &[
    Row {
        group: "mail_write",
        action: "draft",
        inner: "mail_draft",
        outside: true,
    },
    Row {
        group: "mail_write",
        action: "reply",
        inner: "mail_reply",
        outside: true,
    },
    Row {
        group: "mail_write",
        action: "forward",
        inner: "mail_forward",
        outside: true,
    },
    // Opens an unsent email in Mail's window; declared in `assist_tools/mail_send.rs`.
    Row {
        group: "mail_write",
        action: "compose",
        inner: "mail_compose",
        outside: false,
    },
];

/// The mail writing tools of the AI apps server, registered in the catalog.
pub(crate) struct McpMailWriteTools;

/// What a checked call asks for. `account` is `None` only for a new message
/// that names none. An empty `to`, `cc` or subject of a reply or forward keeps
/// what the original gives.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Call {
    account: Option<String>,
    kind: Kind,
    to: Vec<String>,
    cc: Vec<String>,
    subject: Option<String>,
    body: String,
    /// A forward takes the files of the original along.
    with_attachments: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Kind {
    New,
    Reply { reference: MailRefV1, all: bool },
    Forward { reference: MailRefV1 },
}

// -- arguments ---------------------------------------------------------------

fn id_text(value: Option<&Value>, key: &'static str, max: usize) -> Result<String, ToolRefusal> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty() && text.len() <= max)
        .filter(|text| !text.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or(ToolRefusal::Argument(key))
}

fn reference(value: &Value) -> Result<MailRefV1, ToolRefusal> {
    if !only_keys(value, &["account", "folder", "uid"]) {
        return Err(ToolRefusal::Invalid);
    }
    let uid = value
        .get("uid")
        .and_then(Value::as_u64)
        .and_then(|uid| u32::try_from(uid).ok())
        .filter(|uid| *uid != 0)
        .ok_or(ToolRefusal::Argument("uid"))?;
    let reference = MailRefV1 {
        account: id_text(value.get("account"), "account", MAX_REF_ACCOUNT)?,
        folder: id_text(value.get("folder"), "folder", MAX_REF_FOLDER)?,
        uid,
    };
    zephium_ipc::page_assist::mail_refs_ok(MailScopeV1::Message, std::slice::from_ref(&reference))
        .then_some(reference)
        .ok_or(ToolRefusal::Invalid)
}

/// A plain address: nothing that could end it, add a second one or give it a
/// display name.
fn address_ok(address: &str) -> bool {
    address.chars().count() <= MAX_ADDRESS
        && !address.chars().any(|ch| {
            ch.is_control()
                || ch.is_whitespace()
                || matches!(
                    ch,
                    '<' | '>' | ',' | ';' | '"' | '(' | ')' | '\\' | '[' | ']' | ':'
                )
        })
        && zephium_mail::model::email_ok(address)
}

fn addresses(args: &Value, key: &'static str) -> Result<Vec<String>, ToolRefusal> {
    let list = match args.get(key) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(list)) if list.len() <= MAX_RECIPIENTS => list,
        Some(_) => return Err(ToolRefusal::Argument(key)),
    };
    list.iter()
        .map(|value| {
            value
                .as_str()
                .map(str::trim)
                .filter(|address| address_ok(address))
                .map(str::to_owned)
                .ok_or(ToolRefusal::Argument(key))
        })
        .collect()
}

fn present<'a>(args: &'a Value, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|value| !value.is_null())
}

fn flag(args: &Value, key: &'static str) -> Result<bool, ToolRefusal> {
    match present(args, key) {
        None => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(ToolRefusal::Argument(key)),
    }
}

fn allowed(tool: &str) -> Option<&'static [&'static str]> {
    match tool {
        DRAFT => Some(&["account", "to", "cc", "subject", "body"]),
        REPLY => Some(&["ref", "reference", "all", "body"]),
        FORWARD => Some(&["ref", "reference", "to", "cc", "body", "with_attachments"]),
        SEND => Some(&[
            "account",
            "to",
            "cc",
            "subject",
            "body",
            "reply_to",
            "reply_all",
            "forward_of",
            "with_attachments",
        ]),
        _ => None,
    }
}

/// The email a reply or forward is about; `reference` is the older name.
fn original_of(args: &Value) -> Result<&Value, ToolRefusal> {
    present(args, "ref")
        .or_else(|| present(args, "reference"))
        .ok_or(ToolRefusal::Argument("ref"))
}

/// The one validator behind the preview and the run. `bcc`, `attachments` and
/// any other key are refused.
fn parse(tool: &str, args: &Value) -> Result<Call, ToolRefusal> {
    let keys = allowed(tool).ok_or(ToolRefusal::Invalid)?;
    if !only_keys(args, keys) {
        return Err(ToolRefusal::Invalid);
    }
    let kind = match tool {
        REPLY => Kind::Reply {
            reference: reference(original_of(args)?)?,
            all: flag(args, "all")?,
        },
        FORWARD => Kind::Forward {
            reference: reference(original_of(args)?)?,
        },
        SEND => {
            let all = flag(args, "reply_all")?;
            match (present(args, "reply_to"), present(args, "forward_of")) {
                (Some(value), None) => Kind::Reply {
                    reference: reference(value)?,
                    all,
                },
                (None, Some(value)) if !all => Kind::Forward {
                    reference: reference(value)?,
                },
                (None, None) if !all => Kind::New,
                _ => return Err(ToolRefusal::Invalid),
            }
        }
        _ => Kind::New,
    };
    let account = match &kind {
        Kind::New => match present(args, "account") {
            None => None,
            value => Some(id_text(value, "account", MAX_REF_ACCOUNT)?),
        },
        Kind::Reply { reference, .. } | Kind::Forward { reference } => {
            if present(args, "account")
                .is_some_and(|value| value.as_str() != Some(reference.account.as_str()))
            {
                return Err(ToolRefusal::Invalid);
            }
            Some(reference.account.clone())
        }
    };
    let to = addresses(args, "to")?;
    let cc = addresses(args, "cc")?;
    if to.len() + cc.len() > MAX_RECIPIENTS {
        return Err(ToolRefusal::Invalid);
    }
    // A reply may take its recipients from the original; the rest name them.
    if to.is_empty() && !matches!(kind, Kind::Reply { .. }) {
        return Err(ToolRefusal::Argument("to"));
    }
    let subject = match present(args, "subject") {
        None if kind == Kind::New => return Err(ToolRefusal::Argument("subject")),
        None => None,
        Some(Value::String(text))
            if text.chars().count() <= MAX_SUBJECT && !text.chars().any(char::is_control) =>
        {
            Some(text.trim().to_owned())
        }
        Some(_) => return Err(ToolRefusal::Argument("subject")),
    };
    let body = args
        .get("body")
        .and_then(Value::as_str)
        .filter(|body| body.chars().count() <= MAX_BODY_CHARS)
        .filter(|body| {
            !body
                .chars()
                .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
        })
        .ok_or(ToolRefusal::Argument("body"))?
        .to_owned();
    let with_attachments = match present(args, "with_attachments") {
        None => matches!(kind, Kind::Forward { .. }),
        Some(Value::Bool(with)) if matches!(kind, Kind::Forward { .. }) => *with,
        Some(_) => return Err(ToolRefusal::Argument("with_attachments")),
    };
    Ok(Call {
        with_attachments,
        account,
        kind,
        to,
        cc,
        subject,
        body,
    })
}

/// Private first, then switched off, then the arguments. Pure.
fn check(private: bool, enabled: bool, tool: &str, args: &Value) -> Result<Call, ToolRefusal> {
    if private {
        return Err(ToolRefusal::Private);
    }
    if !enabled {
        return Err(ToolRefusal::Disabled);
    }
    parse(tool, args)
}

fn live_check(request: &ToolRequest) -> Result<Call, ToolRefusal> {
    check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        &request.name,
        &request.args,
    )
}

// -- building ----------------------------------------------------------------

fn refusal_of(error: MailErrorV1) -> ToolRefusal {
    match error {
        MailErrorV1::Private => ToolRefusal::Private,
        MailErrorV1::Disabled => ToolRefusal::Disabled,
        MailErrorV1::InvalidInput => ToolRefusal::Invalid,
        MailErrorV1::NotFound => ToolRefusal::NotFound,
        MailErrorV1::TooLarge => ToolRefusal::TooLarge,
        _ => ToolRefusal::Unavailable,
    }
}

fn plain(list: &[String]) -> Vec<Address> {
    list.iter()
        .map(|email| Address {
            name: None,
            email: email.clone(),
        })
        .collect()
}

/// A built message, the account it leaves from and, for a reply, the subject
/// of the original.
struct Built {
    account: String,
    from: String,
    draft: Draft,
    original_subject: Option<String>,
    /// The forwarded original, when its files go along.
    files_from: Option<MailRefV1>,
}

async fn build(call: Call) -> Result<Built, ToolRefusal> {
    let accounts = ask_accounts().await.map_err(refusal_of)?;
    let (account, from) = match &call.account {
        Some(id) => accounts.into_iter().find(|(account, _)| account == id),
        None => accounts.into_iter().next(),
    }
    .ok_or(ToolRefusal::NotFound)?;
    let kind = match &call.kind {
        Kind::New => AskCompose::New {
            to: call.to.clone(),
            cc: call.cc.clone(),
            subject: call.subject.clone().unwrap_or_default(),
        },
        Kind::Reply { reference, all } => AskCompose::Reply {
            reference: reference.clone(),
            all: *all,
        },
        Kind::Forward { reference } => AskCompose::Forward {
            reference: reference.clone(),
            to: call.to.clone(),
            cc: call.cc.clone(),
        },
    };
    let mut draft = ask_compose(&account, kind, &call.body)
        .await
        .map_err(refusal_of)?;
    let original_subject =
        matches!(call.kind, Kind::Reply { .. }).then(|| original_subject(&draft.subject));
    // What the app names for a reply or forward replaces what was derived.
    if !call.to.is_empty() {
        draft.to = plain(&call.to);
        draft.cc = plain(&call.cc);
    } else if !call.cc.is_empty() {
        draft.cc = plain(&call.cc);
    }
    if let Some(subject) = call.subject {
        draft.subject = subject;
    }
    let files_from = match call.kind {
        Kind::Forward { reference } if call.with_attachments => Some(reference),
        _ => None,
    };
    Ok(Built {
        files_from,
        account,
        from,
        draft,
        original_subject,
    })
}

/// The original's subject, from the `Re: ...` a reply was given.
fn original_subject(reply_subject: &str) -> String {
    reply_subject
        .strip_prefix("Re: ")
        .unwrap_or(reply_subject)
        .chars()
        .take(ORIGINAL_SUBJECT_CHARS)
        .collect()
}

fn list(addresses: &[Address]) -> String {
    addresses
        .iter()
        .map(|address| address.email.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The card: every recipient, the subject, every attachment with its size and the whole text. A reply also names the subject of the original.
fn card(
    tool: &str,
    from: &str,
    draft: &Draft,
    original: Option<&str>,
    files: &[(String, usize)],
) -> ToolPreview {
    let mut rows = vec![
        ("From".to_owned(), from.to_owned()),
        ("To".to_owned(), list(&draft.to)),
        ("Cc".to_owned(), list(&draft.cc)),
        ("Subject".to_owned(), draft.subject.clone()),
        ("Attachments".to_owned(), files_row(files)),
    ];
    if let Some(subject) = original {
        rows.push(("In reply to".to_owned(), subject.to_owned()));
    }
    let label = if tool == SEND {
        "Send this email"
    } else {
        "Save a draft"
    };
    ToolPreview {
        label: label.to_owned(),
        rows,
        body: Some(draft.text.clone()),
        // One message is saved or sent.
        items: 1,
    }
}

// -- send later --------------------------------------------------------------

/// The spec of `mail_send`, which `mail_send_later` takes its arguments from.
pub(crate) fn send_spec() -> Option<ToolSpec> {
    tool_specs().into_iter().find(|spec| spec.def.name == SEND)
}

/// The arguments of `mail_send`, checked as for sending. No gate.
pub(crate) fn parse_send(args: &Value) -> Result<Call, ToolRefusal> {
    parse(SEND, args)
}

/// The card `mail_send` shows for this message.
pub(crate) async fn send_card(call: Call) -> Result<ToolPreview, ToolRefusal> {
    card_of(SEND, build(call).await?).await
}

/// The message `mail_send` would send, with its files, and its account.
pub(crate) async fn send_message(call: Call) -> Result<(String, Draft), ToolRefusal> {
    let built = with_files(build(call).await?).await?;
    Ok((built.account, built.draft))
}

async fn card_of(tool: &str, built: Built) -> Result<ToolPreview, ToolRefusal> {
    let files = match &built.files_from {
        Some(reference) => ask_file_list(&reference.account, &reference.folder, reference.uid)
            .await
            .map_err(refusal_of)?,
        None => Vec::new(),
    };
    Ok(card(
        tool,
        &built.from,
        &built.draft,
        built.original_subject.as_deref(),
        &files,
    ))
}

async fn with_files(mut built: Built) -> Result<Built, ToolRefusal> {
    if let Some(reference) = &built.files_from {
        built.draft.attachments =
            ask_fetch_files(&reference.account, &reference.folder, reference.uid, None)
                .await
                .map_err(refusal_of)?;
    }
    Ok(built)
}

// -- specs -------------------------------------------------------------------

fn spec(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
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
        source: Source::Mail,
        risk,
    }
}

pub(crate) fn tool_specs() -> Vec<ToolSpec> {
    let account = json!({"type": "string", "maxLength": MAX_REF_ACCOUNT});
    let to = json!({
        "type": "array", "minItems": 1, "maxItems": MAX_RECIPIENTS,
        "items": {"type": "string", "maxLength": MAX_ADDRESS}
    });
    let cc = json!({
        "type": "array", "maxItems": MAX_RECIPIENTS,
        "items": {"type": "string", "maxLength": MAX_ADDRESS}
    });
    let subject = json!({"type": "string", "maxLength": MAX_SUBJECT});
    let body = json!({"type": "string", "maxLength": MAX_BODY_CHARS});
    let message = json!({
        "type": "object",
        "properties": {
            "account": account,
            "folder": {"type": "string", "maxLength": MAX_REF_FOLDER},
            "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
        },
        "required": ["account", "folder", "uid"],
        "additionalProperties": false
    });
    vec![
        spec(
            DRAFT,
            "Save a new plain-text email as a draft. Nothing is sent.",
            json!({"account": account, "to": to, "cc": cc, "subject": subject, "body": body}),
            &["to", "subject", "body"],
            Risk::Change,
        ),
        spec(
            REPLY,
            "Save a reply to an email as a draft; all: true answers everyone. Nothing is sent.",
            json!({"ref": message, "all": {"type": "boolean"}, "body": body}),
            &["ref", "body"],
            Risk::Change,
        ),
        spec(
            FORWARD,
            "Save a forward of an email as a draft, with its attachments. Nothing is sent.",
            json!({
                "ref": message, "to": to, "cc": cc, "body": body,
                "with_attachments": {"type": "boolean"}
            }),
            &["ref", "to", "body"],
            Risk::Change,
        ),
        spec(
            SEND,
            "Send a plain-text email after the person approves it. A new email needs to and subject. \
             With reply_to (reply_all answers everyone) the recipients and subject come from the \
             original unless given; with forward_of name to.",
            json!({
                "account": account, "to": to, "cc": cc, "subject": subject, "body": body,
                "reply_to": message, "reply_all": {"type": "boolean"}, "forward_of": message,
                "with_attachments": {"type": "boolean"}
            }),
            &["body"],
            Risk::Outward,
        ),
    ]
}

impl AppTools for McpMailWriteTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn sending_account<'a>(&'a self, request: &'a ToolRequest) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            let call = live_check(request).ok()?;
            match call.account {
                Some(account) => Some(account),
                // The same default `build` takes.
                None => ask_accounts()
                    .await
                    .ok()?
                    .into_iter()
                    .next()
                    .map(|(account, _)| account),
            }
        })
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move { card_of(&request.name, build(live_check(request)?).await?).await })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let built = with_files(build(live_check(request)?).await?).await?;
            let content = if request.name == SEND {
                ask_send_draft(&built.account, &built.draft)
                    .await
                    .map_err(refusal_of)?;
                "Sent."
            } else {
                ask_save_draft(&built.account, &built.draft)
                    .await
                    .map_err(refusal_of)?;
                "Saved as a draft."
            };
            Ok(ToolOutput {
                content: content.to_owned(),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn original() -> Value {
        json!({"account": "m1", "folder": "INBOX", "uid": 3})
    }

    #[test]
    fn specs_are_closed_and_only_send_is_outward() {
        let specs = McpMailWriteTools.specs();
        let names: Vec<&str> = specs.iter().map(|tool| tool.def.name.as_str()).collect();
        assert_eq!(names, [DRAFT, REPLY, FORWARD, SEND]);
        for tool in &specs {
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
            let outward = tool.def.name == SEND;
            assert_eq!(tool.risk == Risk::Outward, outward);
            assert_eq!(tool.risk == Risk::Change, !outward);
            for key in ["bcc", "attachments"] {
                assert!(tool.def.schema["properties"].get(key).is_none());
            }
        }
    }

    #[test]
    fn gates_come_first() {
        assert_eq!(
            check(true, false, SEND, &json!({})),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            check(false, false, SEND, &json!({})),
            Err(ToolRefusal::Disabled)
        );
    }

    #[test]
    fn good_calls_are_read() {
        let new = json!({"to": ["a@x.org"], "subject": "Hi", "body": "Hello\n"});
        assert_eq!(parse(DRAFT, &new).unwrap().kind, Kind::New);
        assert!(parse(SEND, &new).is_ok());
        let reply = parse(
            SEND,
            &json!({"reply_to": original(), "reply_all": true, "body": "ok"}),
        )
        .unwrap();
        assert!(matches!(reply.kind, Kind::Reply { all: true, .. }));
        assert_eq!(reply.account.as_deref(), Some("m1"));
        let forward = json!({"forward_of": original(), "to": ["a@x.org"], "body": ""});
        assert!(matches!(
            parse(SEND, &forward).unwrap().kind,
            Kind::Forward { .. }
        ));
    }

    #[test]
    fn a_forward_takes_the_files_along_unless_told_not_to() {
        let mut args = json!({"reference": original(), "to": ["a@x.org"], "body": ""});
        assert!(parse(FORWARD, &args).unwrap().with_attachments);
        args["with_attachments"] = json!(false);
        assert!(!parse(FORWARD, &args).unwrap().with_attachments);
        args["with_attachments"] = json!("no");
        assert_eq!(
            parse(FORWARD, &args),
            Err(ToolRefusal::Argument("with_attachments"))
        );
        let new = json!({"to": ["a@x.org"], "subject": "s", "body": "b", "with_attachments": true});
        assert_eq!(
            parse(SEND, &new),
            Err(ToolRefusal::Argument("with_attachments"))
        );
        let row = card(
            SEND,
            "me",
            &Draft::default(),
            None,
            &[("a.pdf".to_owned(), 9)],
        );
        assert_eq!(row.rows[4].1, "a.pdf (9 B)");
    }

    #[test]
    fn hidden_recipients_attachments_and_bad_shapes_are_invalid() {
        let base = json!({"to": ["a@x.org"], "subject": "Hi", "body": "b"});
        let with = |key: &str, value: Value| {
            let mut args = base.clone();
            args[key] = value;
            args
        };
        for (args, refusal) in [
            (with("bcc", json!(["b@x.org"])), ToolRefusal::Invalid),
            (with("attachments", json!([])), ToolRefusal::Invalid),
            (with("to", json!([])), ToolRefusal::Argument("to")),
            (
                with("to", json!(["Ann <a@x.org>"])),
                ToolRefusal::Argument("to"),
            ),
            (
                with("to", json!(["a@x.org,b@x.org"])),
                ToolRefusal::Argument("to"),
            ),
            (with("cc", json!(vec!["a@x.org"; 20])), ToolRefusal::Invalid),
            (
                with("subject", json!("a\nBcc: b@x.org")),
                ToolRefusal::Argument("subject"),
            ),
            (
                with("body", json!("a".repeat(MAX_BODY_CHARS + 1))),
                ToolRefusal::Argument("body"),
            ),
            (with("reply_all", json!(true)), ToolRefusal::Invalid),
            (
                json!({"to": ["a@x.org"], "body": "b"}),
                ToolRefusal::Argument("subject"),
            ),
            (
                json!({"reply_to": original(), "forward_of": original(), "body": "b"}),
                ToolRefusal::Invalid,
            ),
            (
                json!({"reply_to": original(), "account": "m2", "body": "b"}),
                ToolRefusal::Invalid,
            ),
        ] {
            assert_eq!(parse(SEND, &args), Err(refusal), "{args}");
        }
    }

    #[test]
    fn the_card_shows_every_recipient_and_the_whole_text() {
        let draft = Draft {
            to: plain(&["a@x.org".to_owned(), "b@x.org".to_owned()]),
            cc: plain(&["c@x.org".to_owned()]),
            subject: "Re: Plan".to_owned(),
            text: "line\n".repeat(500),
            ..Draft::default()
        };
        let preview = card(SEND, "me@x.org", &draft, Some("Plan"), &[]);
        assert_eq!(preview.label, "Send this email");
        let names: Vec<&str> = preview.rows.iter().map(|row| row.0.as_str()).collect();
        assert_eq!(
            names,
            ["From", "To", "Cc", "Subject", "Attachments", "In reply to"]
        );
        assert_eq!(preview.rows[1].1, "a@x.org, b@x.org");
        assert_eq!(preview.rows[2].1, "c@x.org", "the card shows Cc");
        assert_eq!(preview.rows[4].1, "None");
        assert_eq!(
            preview.rows[5].1, "Plan",
            "a reply shows the original subject"
        );
        assert_eq!(preview.body.as_deref(), Some(draft.text.as_str()));
        assert_eq!(
            card(DRAFT, "me@x.org", &draft, None, &[]).label,
            "Save a draft"
        );
        for spec in tool_specs() {
            assert!(!spec.risk.is_look(), "{}", spec.def.name);
            let card = card(&spec.def.name, "me@x.org", &draft, None, &[]);
            assert_eq!(card.items, 1, "{}", spec.def.name);
        }
        assert_eq!(
            original_subject(&format!("Re: {}", "s".repeat(200))).len(),
            120
        );
    }
}
