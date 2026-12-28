//! Mail compose for Ask Zephium (T-585): `mail_compose` opens an unsent message
//! in the Mail compose window for the person to read, change and send. It sends
//! nothing. Sending is `mail_send`, which Ask Zephium and outside AI apps share
//! from `mcp_server/tools/mail_write.rs` (T-1336). There is no Bcc, no attachment
//! and no reply-to argument, so no recipient can be hidden and nothing can be
//! attached; every address, the subject and the body go through one validator
//! that the preview and the run share, so what the card shows is exactly what is
//! opened (`docs/fork-ask-zephium.md`, D8). Whether a tool may run without a
//! question is decided by the service's permission rules before `run` is called.

use serde_json::{json, Value};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
    MAX_RESULT_BYTES,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{one_line, spec};
use super::mail_read::{mail_gate, refusal_of};

const COMPOSE: &str = "mail_compose";
/// Most recipients, To and Cc together.
const MAX_RECIPIENTS: usize = 20;
const MAX_ADDRESS: usize = 254;
const MAX_SUBJECT: usize = 200;
const MAX_BODY_BYTES: usize = 24 * 1024;

/// The row of `mail_send`, the group of sending. Its tool is shared with outside
/// AI apps and declared in `mcp_server/tools/mail_write.rs`.
pub(super) const ROWS: &[Row] = &[Row {
    group: "mail_send",
    action: "send",
    inner: "mail_send",
    outside: true,
}];

pub(crate) struct MailSendTools {
    app: tauri::AppHandle,
}

impl MailSendTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

/// A checked message. Addresses are trimmed and merged without regard to case;
/// an address named in To is not repeated in Cc.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Message {
    to: Vec<String>,
    cc: Vec<String>,
    subject: String,
    body: String,
}

/// Characters an address may never hold: they could end the address, add a
/// second one or turn it into a display-name form.
fn address_char_refused(ch: char) -> bool {
    ch.is_control()
        || ch.is_whitespace()
        || matches!(
            ch,
            '<' | '>' | ',' | ';' | '"' | '(' | ')' | '\\' | '[' | ']' | ':'
        )
}

/// A plain `local@domain` address: one `@`, a dotted ASCII domain, no
/// separator, quote, bracket or control character anywhere.
fn address_ok(address: &str) -> bool {
    if address.is_empty() || address.chars().count() > MAX_ADDRESS {
        return false;
    }
    if !address.is_ascii() || address.chars().any(address_char_refused) {
        return false;
    }
    let Some((local, domain)) = address.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || local.len() > 64
        || domain.contains('@')
        || !domain.contains('.')
        || domain.starts_with(['.', '-'])
        || domain.ends_with(['.', '-'])
        || domain.contains("..")
        || !domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return false;
    }
    zephium_mail::model::email_ok(address)
}

pub(super) fn address_list(
    args: &Value,
    key: &'static str,
    required: bool,
) -> Result<Vec<String>, ToolRefusal> {
    let list = match args.get(key) {
        None | Some(Value::Null) if !required => return Ok(Vec::new()),
        Some(Value::Array(list)) => list,
        _ => return Err(ToolRefusal::Argument(key)),
    };
    if list.len() > MAX_RECIPIENTS || (required && list.is_empty()) {
        return Err(ToolRefusal::Argument(key));
    }
    list.iter()
        .map(|value| {
            let address = value.as_str().ok_or(ToolRefusal::Argument(key))?.trim();
            address_ok(address)
                .then(|| address.to_owned())
                .ok_or(ToolRefusal::Argument(key))
        })
        .collect()
}

/// The one validator behind the preview and the run.
fn validate(tool: &str, args: &Value) -> Result<Message, ToolRefusal> {
    if tool != COMPOSE {
        return Err(ToolRefusal::Invalid);
    }
    // `account`, `bcc`, `attachments`, `reply_to` and any other key end here.
    if !only_keys(args, &["to", "cc", "subject", "body"]) {
        return Err(ToolRefusal::Invalid);
    }
    let to = address_list(args, "to", true)?;
    let cc = address_list(args, "cc", false)?;
    if to.len() + cc.len() > MAX_RECIPIENTS {
        return Err(ToolRefusal::Invalid);
    }
    let subject = match args.get("subject") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(_) => return Err(ToolRefusal::Argument("subject")),
    };
    if subject.chars().count() > MAX_SUBJECT || subject.chars().any(char::is_control) {
        return Err(ToolRefusal::Argument("subject"));
    }
    let body = match args.get("body") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(_) => return Err(ToolRefusal::Argument("body")),
    };
    if body.len() > MAX_BODY_BYTES
        || body
            .chars()
            .any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
    {
        return Err(ToolRefusal::Argument("body"));
    }
    if subject.is_empty() && body.trim().is_empty() {
        return Err(ToolRefusal::Invalid);
    }
    // Merge duplicates, case-insensitively; the first spelling stays.
    let mut seen: Vec<String> = Vec::new();
    let mut unique = |list: Vec<String>| -> Vec<String> {
        list.into_iter()
            .filter(|address| {
                let key = address.to_lowercase();
                if seen.contains(&key) {
                    false
                } else {
                    seen.push(key);
                    true
                }
            })
            .collect()
    };
    let to = unique(to);
    let cc = unique(cc);
    Ok(Message {
        to,
        cc,
        subject,
        body,
    })
}

/// The card of an unsent message: exactly the fields that will be opened, in a
/// fixed order, with the full body. Cc is left out when it is empty.
fn preview_of(from: &str, message: &Message) -> ToolPreview {
    let mut rows = vec![
        ("From".to_owned(), one_line(from, 254)),
        ("To".to_owned(), message.to.join(", ")),
    ];
    if !message.cc.is_empty() {
        rows.push(("Cc".to_owned(), message.cc.join(", ")));
    }
    rows.push(("Subject".to_owned(), message.subject.clone()));
    rows.push(("Attachments".to_owned(), "None".to_owned()));
    ToolPreview {
        label: "Open an unsent email".to_owned(),
        rows,
        body: Some(message.body.clone()),
        items: 1,
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let addresses = json!({
        "type": "array",
        "items": {"type": "string", "maxLength": MAX_ADDRESS},
        "maxItems": MAX_RECIPIENTS
    });
    let subject = json!({"type": "string", "maxLength": MAX_SUBJECT});
    let body = json!({"type": "string", "maxLength": MAX_BODY_BYTES});
    vec![spec(
        COMPOSE,
        "Open an unsent email in the Mail compose window, filled in, for the person to read, change and send. Nothing is sent.",
        json!({"to": addresses.clone(), "cc": addresses, "subject": subject, "body": body}),
        &["to"],
        Source::Mail,
        Risk::Change,
    )]
}

/// Gates in their order (private, switched off), then the validator.
pub(super) fn check(
    private: bool,
    enabled: bool,
    tool: &str,
    args: &Value,
) -> Result<Message, ToolRefusal> {
    mail_gate(private, enabled)?;
    validate(tool, args)
}

fn live_check(tool: &str, args: &Value) -> Result<Message, ToolRefusal> {
    check(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
        tool,
        args,
    )
}

impl AppTools for MailSendTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            let message = live_check(&request.name, &request.args)?;
            let (_, from) = crate::mail::ask_account(None).await.map_err(refusal_of)?;
            Ok(preview_of(&from, &message))
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            // Validated again from the request alone: nothing that was not in
            // the previewed request is read.
            let message = live_check(&request.name, &request.args)?;
            crate::mail::ask_account(None).await.map_err(refusal_of)?;
            if !crate::mail::ask_open_compose(
                &self.app,
                &message.to,
                &message.cc,
                &message.subject,
                &message.body,
            ) {
                return Err(ToolRefusal::Unavailable);
            }
            let content = "Opened an unsent email for the person to review and send.";
            debug_assert!(content.len() <= MAX_RESULT_BYTES);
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

    fn call(extra: Value) -> Value {
        let mut args = json!({
            "to": ["ann@example.com"],
            "subject": "Hello",
            "body": "Hi Ann,\nsee you at 10.\n"
        });
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            args[key] = value;
        }
        args
    }

    #[test]
    fn a_normal_message_passes_and_keeps_its_fields() {
        let message = validate(COMPOSE, &call(json!({"cc": ["bob@example.org"]}))).unwrap();
        assert_eq!(message.to, ["ann@example.com"]);
        assert_eq!(message.cc, ["bob@example.org"]);
        assert_eq!(message.subject, "Hello");
        assert_eq!(message.body, "Hi Ann,\nsee you at 10.\n");
    }

    #[test]
    fn spaces_around_an_address_are_trimmed_before_it_is_checked() {
        let message = validate(COMPOSE, &call(json!({"to": ["  ann@example.com\t"]}))).unwrap();
        assert_eq!(message.to, ["ann@example.com"]);
    }

    #[test]
    fn hostile_addresses_are_refused() {
        let too_long = format!("{}@example.com", "a".repeat(250));
        for bad in [
            "a@b.c, d@e.f",
            "a@b.c;d@e.f",
            "a@b.c\r\nBcc: x@y.z",
            "a@b.c\nBcc: x@y.z",
            "\"x\" <a@b.c>",
            "x <a@b.c>",
            "<a@b.c>",
            "a b@c.d",
            "a@b c.d",
            "a@b",
            "a@.c.d",
            "a@b..c",
            "@b.c",
            "a@",
            "a@@b.c",
            "a@b.c@d.e",
            "a@b.c\u{0}",
            "a@b\t.c",
            "a\n@b.c",
            "ü@b.c",
            "a@bücher.de",
            "a@b.c:25",
            "(x)a@b.c",
            "a[1]@b.c",
            "",
            &too_long,
        ] {
            assert_eq!(
                validate(COMPOSE, &call(json!({"to": [bad]}))),
                Err(ToolRefusal::Argument("to")),
                "{bad:?}"
            );
        }
        let exactly_254 = format!("{}@{}.com", "a".repeat(60), "b".repeat(189));
        assert_eq!(exactly_254.len(), 254);
        assert!(
            address_ok(&exactly_254),
            "254 characters is within the bound"
        );
        assert!(
            !address_ok(&format!("a{exactly_254}")),
            "255 characters is not"
        );
    }

    #[test]
    fn recipients_are_bounded_and_duplicates_are_merged() {
        let twenty: Vec<String> = (0..20).map(|n| format!("u{n}@example.com")).collect();
        assert!(validate(COMPOSE, &call(json!({"to": twenty}))).is_ok());
        let twenty_one: Vec<String> = (0..21).map(|n| format!("u{n}@example.com")).collect();
        assert_eq!(
            validate(COMPOSE, &call(json!({"to": twenty_one}))),
            Err(ToolRefusal::Argument("to"))
        );
        let split_to: Vec<String> = (0..11).map(|n| format!("t{n}@example.com")).collect();
        let split_cc: Vec<String> = (0..10).map(|n| format!("c{n}@example.com")).collect();
        assert_eq!(
            validate(COMPOSE, &call(json!({"to": split_to, "cc": split_cc}))),
            Err(ToolRefusal::Invalid),
            "to and cc together"
        );
        let merged = validate(
            COMPOSE,
            &call(json!({"to": ["A@Example.com", "a@example.com", " b@example.com "], "cc": ["B@EXAMPLE.COM", "c@example.com"]})),
        )
        .unwrap();
        assert_eq!(merged.to, ["A@Example.com", "b@example.com"]);
        assert_eq!(merged.cc, ["c@example.com"]);
        assert_eq!(
            validate(COMPOSE, &call(json!({"to": []}))),
            Err(ToolRefusal::Argument("to"))
        );
        assert_eq!(
            validate(COMPOSE, &json!({"subject": "x"})),
            Err(ToolRefusal::Argument("to"))
        );
        assert_eq!(
            validate(COMPOSE, &call(json!({"to": "ann@example.com"}))),
            Err(ToolRefusal::Argument("to"))
        );
        assert_eq!(
            validate(COMPOSE, &call(json!({"cc": "x@y.zz"}))),
            Err(ToolRefusal::Argument("cc"))
        );
    }

    #[test]
    fn subject_and_body_are_bounded_and_clean() {
        assert_eq!(
            validate(COMPOSE, &call(json!({"subject": "a\rb"}))),
            Err(ToolRefusal::Argument("subject"))
        );
        assert_eq!(
            validate(COMPOSE, &call(json!({"subject": "a\nb"}))),
            Err(ToolRefusal::Argument("subject"))
        );
        assert_eq!(
            validate(COMPOSE, &call(json!({"subject": "a\tb"}))),
            Err(ToolRefusal::Argument("subject"))
        );
        assert_eq!(
            validate(COMPOSE, &call(json!({"subject": "s".repeat(201)}))),
            Err(ToolRefusal::Argument("subject"))
        );
        assert!(validate(COMPOSE, &call(json!({"subject": "s".repeat(200)}))).is_ok());
        assert!(validate(COMPOSE, &call(json!({"body": "x".repeat(MAX_BODY_BYTES)}))).is_ok());
        assert_eq!(
            validate(
                COMPOSE,
                &call(json!({"body": "x".repeat(MAX_BODY_BYTES + 1)}))
            ),
            Err(ToolRefusal::Argument("body"))
        );
        for bad in ["a\rb", "a\u{7}b", "a\u{0}b", "a\u{1b}[31m"] {
            assert_eq!(
                validate(COMPOSE, &call(json!({"body": bad}))),
                Err(ToolRefusal::Argument("body")),
                "{bad:?}"
            );
        }
        assert!(validate(COMPOSE, &call(json!({"body": "tab\there\nnext"}))).is_ok());
        assert_eq!(
            validate(COMPOSE, &call(json!({"subject": "", "body": "  \n"}))),
            Err(ToolRefusal::Invalid),
            "empty subject and body"
        );
        assert!(validate(COMPOSE, &call(json!({"subject": "", "body": "only body"}))).is_ok());
        assert!(validate(
            COMPOSE,
            &call(json!({"subject": "only subject", "body": ""}))
        )
        .is_ok());
    }

    #[test]
    fn hidden_recipients_attachments_account_and_unknown_keys_are_refused() {
        for key in [
            "account",
            "bcc",
            "attachments",
            "attachment",
            "reply_to",
            "html",
            "from",
            "headers",
            "in_reply_to",
            "extra",
        ] {
            assert_eq!(
                validate(COMPOSE, &call(json!({ key: ["x@y.zz"] }))),
                Err(ToolRefusal::Invalid),
                "{key}"
            );
        }
        assert_eq!(
            validate("mail_send", &call(json!({}))),
            Err(ToolRefusal::Invalid),
            "the send tool is not declared here"
        );
        assert_eq!(validate(COMPOSE, &Value::Null), Err(ToolRefusal::Invalid));
    }

    #[test]
    fn the_preview_rows_are_exactly_the_request_fields() {
        let args = call(json!({"cc": ["bob@example.org"]}));
        let message = validate(COMPOSE, &args).unwrap();
        let preview = preview_of("me@example.net", &message);
        assert_eq!(preview.label, "Open an unsent email");
        assert_eq!(
            preview.rows,
            [
                ("From".to_owned(), "me@example.net".to_owned()),
                ("To".to_owned(), "ann@example.com".to_owned()),
                ("Cc".to_owned(), "bob@example.org".to_owned()),
                ("Subject".to_owned(), "Hello".to_owned()),
                ("Attachments".to_owned(), "None".to_owned()),
            ]
        );
        assert_eq!(preview.body.as_deref(), Some("Hi Ann,\nsee you at 10.\n"));
        assert_eq!(preview.items, 1, "one unsent email is one change");
        // Cc is left out when empty.
        let plain = preview_of(
            "me@example.net",
            &validate(COMPOSE, &call(json!({}))).unwrap(),
        );
        assert!(plain.rows.iter().all(|(name, _)| name != "Cc"));
    }

    #[test]
    fn two_identical_requests_have_identical_previews() {
        let args = call(
            json!({"cc": ["bob@example.org", "BOB@example.org"], "to": ["ann@example.com", "ANN@example.com"]}),
        );
        let first = preview_of("me@example.net", &validate(COMPOSE, &args).unwrap());
        let second = preview_of("me@example.net", &validate(COMPOSE, &args.clone()).unwrap());
        assert_eq!(first, second);
        // The preview is built from the validated message, so a duplicate
        // never appears twice and what is shown is what would be opened.
        assert_eq!(first.rows[1].1, "ann@example.com");
    }

    #[test]
    fn the_gates_are_private_then_disabled_then_the_arguments() {
        assert_eq!(
            check(true, true, COMPOSE, &json!({"junk": 1})).map(|_| ()),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            check(true, false, COMPOSE, &call(json!({}))).map(|_| ()),
            Err(ToolRefusal::Private)
        );
        assert_eq!(
            check(false, false, COMPOSE, &json!({"junk": 1})).map(|_| ()),
            Err(ToolRefusal::Disabled)
        );
        assert_eq!(
            check(false, true, COMPOSE, &json!({"junk": 1})).map(|_| ()),
            Err(ToolRefusal::Invalid)
        );
        assert!(check(false, true, COMPOSE, &call(json!({}))).is_ok());
    }

    #[test]
    fn compose_is_a_change_with_a_closed_schema_and_no_hidden_field() {
        let specs = tool_specs();
        assert_eq!(specs.len(), 1);
        assert_eq!(
            (specs[0].def.name.as_str(), specs[0].risk),
            (COMPOSE, Risk::Change)
        );
        assert_eq!(specs[0].source, Source::Mail);
        assert_eq!(specs[0].def.schema["additionalProperties"], json!(false));
        let properties = specs[0].def.schema["properties"].as_object().unwrap();
        for hidden in ["account", "bcc", "attachments"] {
            assert!(!properties.contains_key(hidden), "{hidden}");
        }
    }
}
