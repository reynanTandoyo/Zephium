//! Undo for the changes of outside AI apps (T-1074): read or unread, flags and
//! a created event. The operation that puts things back is stored in the activity row and
//! runs once, only when the person asks for it. Moves keep no Undo yet.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use tauri::AppHandle;
use zephium_core::mcp_server::{McpActivity, MAX_MCP_UNDO_BYTES};
use zephium_ipc::page_assist::MailRefV1;

use crate::mail::AskOrg;

/// What puts one call back. `read` and `flagged` are the values to restore.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum UndoOp {
    MarkRead {
        #[serde(serialize_with = "pack", deserialize_with = "unpack")]
        refs: Vec<MailRefV1>,
        read: bool,
    },
    Flag {
        #[serde(serialize_with = "pack", deserialize_with = "unpack")]
        refs: Vec<MailRefV1>,
        flagged: bool,
    },
    DeleteCreated {
        calendar: String,
        uid: String,
    },
}

impl UndoOp {
    /// The text for the activity row; `None` (no Undo) when it is too long.
    pub(super) fn to_text(&self) -> Option<String> {
        serde_json::to_string(self)
            .ok()
            .filter(|text| text.len() <= MAX_MCP_UNDO_BYTES)
    }

    fn from_text(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }
}

/// Account, folder and the uids of its messages.
type Group = (String, String, Vec<u32>);

fn grouped(refs: &[MailRefV1]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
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
}

/// Stores the refs grouped, so a full call on one folder fits in the row.
fn pack<S: Serializer>(refs: &[MailRefV1], serializer: S) -> Result<S::Ok, S::Error> {
    grouped(refs).serialize(serializer)
}

/// Reads grouped refs, or the one-by-one form of older rows.
fn unpack<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<MailRefV1>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Grouped(Vec<Group>),
        Single(Vec<MailRefV1>),
    }
    Ok(match Stored::deserialize(deserializer)? {
        Stored::Single(refs) => refs,
        Stored::Grouped(groups) => groups
            .into_iter()
            .flat_map(|(account, folder, uids)| {
                uids.into_iter().map(move |uid| MailRefV1 {
                    account: account.clone(),
                    folder: folder.clone(),
                    uid,
                })
            })
            .collect(),
    })
}

/// The line `calendar_create` ends its answer with.
const CREATED_REF: &str = "\nevent-ref: ";

/// Splits the event reference off a `calendar_create` answer: the text without
/// it, and the Undo that deletes that event.
pub(super) fn created(content: &str) -> (&str, Option<UndoOp>) {
    let Some((text, named)) = content.rsplit_once(CREATED_REF) else {
        return (content, None);
    };
    let op = serde_json::from_str::<(String, String)>(named)
        .ok()
        .map(|(calendar, uid)| UndoOp::DeleteCreated { calendar, uid });
    (text, op)
}

/// The refs whose state differs from `target`. A message whose state is not
/// known is left out.
fn changing(states: &[(MailRefV1, Option<bool>)], target: bool) -> Vec<MailRefV1> {
    let mut out: Vec<MailRefV1> = Vec::new();
    for (reference, state) in states {
        if state.is_some_and(|state| state != target) && !out.contains(reference) {
            out.push(reference.clone());
        }
    }
    out
}

/// The Undo of a call of the MCP tool `tool`, read before it runs.
pub(super) async fn before(tool: &str, args: &Value) -> Option<UndoOp> {
    let (key, flag) = match tool {
        "mail_mark_read" => ("read", false),
        "mail_flag" => ("flagged", true),
        _ => return None,
    };
    let target = args.get(key)?.as_bool()?;
    let refs: Vec<MailRefV1> = serde_json::from_value(args.get("refs")?.clone()).ok()?;
    // The tool takes no more than this; do not read the cache for a longer list.
    if refs.len() > zephium_ipc::page_assist::PAGE_ASSIST_MAX_MAIL_REFS {
        return None;
    }
    let mut states = Vec::with_capacity(refs.len());
    // One at a time: the answer names a uid only, which two folders may share.
    for reference in refs {
        let found = crate::mail::ask_tools::ask_flag_state(std::slice::from_ref(&reference))
            .await
            .ok()?;
        let state = found
            .first()
            .map(|(_, seen, flagged)| if flag { *flagged } else { *seen });
        states.push((reference, state));
    }
    let refs = changing(&states, target);
    if refs.is_empty() {
        return None;
    }
    Some(if flag {
        UndoOp::Flag {
            refs,
            flagged: !target,
        }
    } else {
        UndoOp::MarkRead {
            refs,
            read: !target,
        }
    })
}

/// Finds row `id` and takes its Undo through `take`, which clears it, so a
/// second call gets `None`.
pub(super) fn claim(
    id: i64,
    rows: &[McpActivity],
    take: impl FnOnce(i64) -> Option<Option<String>>,
) -> Option<(McpActivity, UndoOp)> {
    let row = rows.iter().find(|row| row.id == id)?.clone();
    let op = UndoOp::from_text(&take(id)??)?;
    Some((row, op))
}

async fn organize(app: &AppHandle, refs: &[MailRefV1], action: AskOrg) -> bool {
    let mut ok = true;
    for (account, folder, uids) in grouped(refs) {
        // A failed group does not stop the others from being put back.
        ok &= crate::mail::ask_tools::ask_organize(app, &account, &folder, &uids, &action)
            .await
            .is_ok();
    }
    ok
}

/// Deletes exactly the event `uid` of `calendar`, unless it has since gained
/// guests or a repeat.
async fn delete_created(app: &AppHandle, calendar: &str, uid: &str) -> bool {
    if !crate::calendar::ask_enabled() {
        return false;
    }
    let Ok(service) = crate::calendar::ask_service(app) else {
        return false;
    };
    let plain = service
        .find_by_uid(uid)
        .into_iter()
        .find(|item| item.calendar_id == calendar)
        .is_some_and(|item| {
            let event = item.event;
            !event.is_recurring()
                && event.recurrence_id.is_none()
                && event.overrides.is_empty()
                && event.attendees.is_empty()
        });
    if !plain || service.delete_event(calendar, uid).await.is_err() {
        return false;
    }
    crate::calendar::ask_changed(app);
    true
}

/// Runs `op`. `true` when everything was put back.
pub(super) async fn apply(app: &AppHandle, op: &UndoOp) -> bool {
    match op {
        UndoOp::MarkRead { refs, read } => organize(app, refs, AskOrg::MarkRead(*read)).await,
        UndoOp::Flag { refs, flagged } => organize(app, refs, AskOrg::Flag(*flagged)).await,
        UndoOp::DeleteCreated { calendar, uid } => delete_created(app, calendar, uid).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use zephium_core::ids::ProfileId;

    fn reference(folder: &str, uid: u32) -> MailRefV1 {
        MailRefV1 {
            account: "account".to_owned(),
            folder: folder.to_owned(),
            uid,
        }
    }

    #[test]
    fn an_op_round_trips_within_the_limit() {
        let ops = [
            UndoOp::MarkRead {
                refs: vec![reference("INBOX", 1)],
                read: false,
            },
            UndoOp::Flag {
                refs: vec![reference("INBOX", 2)],
                flagged: true,
            },
            UndoOp::DeleteCreated {
                calendar: "cal".to_owned(),
                uid: "uid".to_owned(),
            },
        ];
        for op in ops {
            let text = op.to_text().expect("fits");
            assert!(text.len() <= MAX_MCP_UNDO_BYTES);
            assert_eq!(UndoOp::from_text(&text), Some(op));
        }
        let long = UndoOp::MarkRead {
            refs: (1..=50)
                .map(|uid| reference(&format!("{uid}{}", "f".repeat(100)), uid))
                .collect(),
            read: true,
        };
        assert_eq!(long.to_text(), None);
    }

    #[test]
    fn fifty_refs_of_one_folder_fit() {
        let op = UndoOp::Flag {
            refs: (0..50)
                .map(|uid| reference(&"f".repeat(256), u32::MAX - uid))
                .collect(),
            flagged: true,
        };
        let text = op.to_text().expect("fits");
        assert_eq!(UndoOp::from_text(&text), Some(op));
    }

    #[test]
    fn an_old_row_is_still_read() {
        let old =
            r#"{"MarkRead":{"refs":[{"account":"account","folder":"INBOX","uid":3}],"read":true}}"#;
        assert_eq!(
            UndoOp::from_text(old),
            Some(UndoOp::MarkRead {
                refs: vec![reference("INBOX", 3)],
                read: true,
            })
        );
    }

    #[test]
    fn a_created_event_carries_an_undo_of_exactly_that_uid() {
        assert!(include_str!("../assist_tools/calendar_write.rs")
            .contains(r#"const CREATED_REF: &str = "event-ref: ";"#));
        let (text, op) = created("Event created.\nevent-ref: [\"cal-1\",\"a\\\"b@zephium\"]");
        assert_eq!(text, "Event created.");
        assert_eq!(
            op,
            Some(UndoOp::DeleteCreated {
                calendar: "cal-1".to_owned(),
                uid: "a\"b@zephium".to_owned(),
            })
        );
        assert_eq!(created("Event created."), ("Event created.", None));
    }

    #[test]
    fn a_second_undo_of_the_same_row_gets_nothing() {
        let op = UndoOp::Flag {
            refs: vec![reference("INBOX", 1)],
            flagged: false,
        };
        let stored = Mutex::new(op.to_text());
        let rows = [McpActivity {
            id: 7,
            profile: ProfileId::from(1),
            at: 0,
            app_id: "app".to_owned(),
            area: "mail".to_owned(),
            tool: "mail_flag".to_owned(),
            risk: "change".to_owned(),
            result: "ok".to_owned(),
            duration_ms: 0,
            undo: None,
        }];
        let take = |_: i64| Some(stored.lock().unwrap().take());
        assert_eq!(claim(7, &rows, take).map(|(_, op)| op), Some(op));
        assert!(claim(7, &rows, take).is_none());
        assert!(claim(8, &rows, take).is_none());
    }

    #[test]
    fn refs_whose_state_does_not_change_are_left_out() {
        let states = [
            (reference("INBOX", 1), Some(false)),
            (reference("INBOX", 2), Some(true)),
            (reference("INBOX", 3), None),
            (reference("Other", 1), Some(false)),
            (reference("INBOX", 1), Some(false)),
        ];
        assert_eq!(
            changing(&states, true),
            [reference("INBOX", 1), reference("Other", 1)]
        );
    }
}
