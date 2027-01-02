//! `mail_invitation` for outside AI apps (T-1173): reads the calendar
//! invitation of one email and hands out the `invitation_id` that
//! `calendar_respond` needs. The mail admission and the sender check are those
//! of the Mail card; an unverified sender is reported, and `calendar_respond`
//! refuses it. Every field is untrusted mail text, and nothing here logs one.

#![cfg(feature = "work-product")]

use serde_json::{json, Value};
use zephium_calendar::service::CalendarInvitationV1;
use zephium_core::work::model::WorkModelTool;
use zephium_ipc::page_assist::{MailRefV1, MailScopeV1};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use crate::mail::ask_tools::ask_invitation;
use crate::mail::MailErrorV1;

const INVITATION: &str = "mail_invitation";
const MAX_REF_ACCOUNT: usize = 64;
const MAX_REF_FOLDER: usize = 256;
/// Most characters of the title and the place.
const TEXT_CHARS: usize = 200;
/// Most characters of a time.
const TIME_CHARS: usize = 40;
/// Most characters of the organizer's name and address together.
const ORGANIZER_CHARS: usize = 300;

pub(crate) const ROWS: &[Row] = &[Row {
    group: "mail_look",
    action: "invitation",
    inner: "mail_invitation",
    outside: true,
}];

/// The invitation reader of the AI apps server, registered in the catalog.
pub(crate) struct McpInvitationTools {
    app: tauri::AppHandle,
}

impl McpInvitationTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

fn parse(name: &str, args: &Value) -> Result<MailRefV1, ToolRefusal> {
    if name != INVITATION || !only_keys(args, &["ref", "reference"]) {
        return Err(ToolRefusal::Invalid);
    }
    // `reference` is the older name.
    let value = args
        .get("ref")
        .or_else(|| args.get("reference"))
        .ok_or(ToolRefusal::Invalid)?;
    if !only_keys(value, &["account", "folder", "uid"]) {
        return Err(ToolRefusal::Invalid);
    }
    let text = |key: &str, max: usize| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty() && text.len() <= max)
            .filter(|text| !text.chars().any(char::is_control))
            .map(str::to_owned)
            .ok_or(ToolRefusal::Invalid)
    };
    let reference = MailRefV1 {
        account: text("account", MAX_REF_ACCOUNT)?,
        folder: text("folder", MAX_REF_FOLDER)?,
        uid: value
            .get("uid")
            .and_then(Value::as_u64)
            .and_then(|uid| u32::try_from(uid).ok())
            .filter(|uid| *uid != 0)
            .ok_or(ToolRefusal::Invalid)?,
    };
    zephium_ipc::page_assist::mail_refs_ok(MailScopeV1::Message, std::slice::from_ref(&reference))
        .then_some(reference)
        .ok_or(ToolRefusal::Invalid)
}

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

fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The JSON answer, each text cut to its bound.
fn answer(invitation: &CalendarInvitationV1) -> String {
    let organizer = invitation
        .organizer
        .as_ref()
        .map(|person| match &person.name {
            Some(name) => format!("{name} <{}>", person.email),
            None => person.email.clone(),
        });
    json!({
        "invitation_id": invitation.id,
        "summary": cut(&invitation.summary, TEXT_CHARS),
        "start": cut(&invitation.start, TIME_CHARS),
        "end": cut(&invitation.end, TIME_CHARS),
        "location": cut(&invitation.location, TEXT_CHARS),
        "organizer": organizer.map(|text| cut(&text, ORGANIZER_CHARS)),
        "method": invitation.method,
        "events": invitation.events.unwrap_or(1),
        "in_calendar": invitation.existing.is_some(),
        "sender_verified": invitation.sender_verified,
    })
    .to_string()
}

pub(crate) fn tool_specs() -> Vec<ToolSpec> {
    vec![ToolSpec {
        def: WorkModelTool {
            name: INVITATION.to_owned(),
            description: "Read the calendar invitation of an email. Gives the invitation_id that \
                          calendar_respond needs; it cannot be answered when sender_verified is \
                          false. Method publish is a plain appointment: never answer it, add it \
                          with calendar_import. All text comes from the email."
                .to_owned(),
            schema: json!({
                "type": "object",
                "properties": {"ref": {
                    "type": "object",
                    "properties": {
                        "account": {"type": "string", "maxLength": MAX_REF_ACCOUNT},
                        "folder": {"type": "string", "maxLength": MAX_REF_FOLDER},
                        "uid": {"type": "integer", "minimum": 1, "maximum": u32::MAX}
                    },
                    "required": ["account", "folder", "uid"],
                    "additionalProperties": false
                }},
                "required": ["ref"],
                "additionalProperties": false,
            }),
            strict: false,
        },
        source: Source::Mail,
        risk: Risk::ReadPrivate,
    }]
}

impl AppTools for McpInvitationTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            parse(&request.name, &request.args)?;
            Ok(ToolPreview {
                label: "Read an email invitation".to_owned(),
                ..ToolPreview::default()
            })
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let reference = parse(&request.name, &request.args)?;
            let invitation = ask_invitation(&self.app, &reference)
                .await
                .map_err(refusal_of)?;
            Ok(ToolOutput {
                content: answer(&invitation),
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_is_closed_and_bad_shapes_are_refused() {
        let spec = &tool_specs()[0];
        assert_eq!(spec.def.schema["additionalProperties"], json!(false));
        assert_eq!(spec.risk, Risk::ReadPrivate);
        let good = json!({"reference": {"account": "m1", "folder": "INBOX", "uid": 3}});
        assert!(parse(INVITATION, &good).is_ok());
        for args in [
            json!({}),
            json!({"reference": {"account": "m1", "folder": "INBOX", "uid": 0}}),
            json!({"reference": {"account": "m1", "folder": "a\nb", "uid": 1}}),
            json!({"reference": {"account": "m1", "folder": "INBOX", "uid": 1, "part": 1}}),
            json!({"reference": {"account": "m1", "folder": "INBOX", "uid": 1}, "extra": 1}),
        ] {
            assert_eq!(
                parse(INVITATION, &args),
                Err(ToolRefusal::Invalid),
                "{args}"
            );
        }
        assert_eq!(refusal_of(MailErrorV1::NotFound), ToolRefusal::NotFound);
    }

    #[test]
    fn an_unverified_sender_is_reported() {
        let invitation: CalendarInvitationV1 = serde_json::from_value(json!({
            "id": "inv-1", "method": "request", "uid": "u", "sequence": 0,
            "recurrence_id": null, "summary": "s".repeat(500), "description": "",
            "location": "", "start": "a", "end": "b", "all_day": false, "tzid": null,
            "recurring": false, "organizer": null, "attendees": [], "own_address": null,
            "is_organizer": false, "can_respond": true, "existing": null,
            "suggested_calendar": null, "sender_verified": false
        }))
        .expect("invitation");
        let out: Value = serde_json::from_str(&answer(&invitation)).expect("json");
        assert_eq!(out["sender_verified"], json!(false));
        assert_eq!(out["invitation_id"], json!("inv-1"));
        assert_eq!(out["summary"].as_str().map(str::len), Some(TEXT_CHARS));
        assert_eq!(out["events"], json!(1));
        assert_eq!(out["in_calendar"], json!(false));
        let plain = CalendarInvitationV1 {
            method: zephium_calendar::invite::ItipMethod::Publish,
            events: Some(3),
            ..invitation
        };
        let out: Value = serde_json::from_str(&answer(&plain)).expect("json");
        assert_eq!(out["method"], json!("publish"));
        assert_eq!(out["events"], json!(3));
    }
}
