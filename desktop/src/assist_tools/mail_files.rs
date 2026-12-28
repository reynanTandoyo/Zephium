//! `mail_attach` (T-1355): adds files to a draft. The files come from another
//! mail, from a finished download or from the system's file window, which only
//! the person can use. The AI never names a path and learns only names and
//! sizes. `download` is not offered to outside AI apps.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri_plugin_dialog::DialogExt as _;
use zephium_core::downloads::{DownloadState, DownloadStoreCall, DownloadStoreReply};
use zephium_core::ids::{DownloadId, ProfileId};
use zephium_core::ports::store::Store as _;
use zephium_ipc::page_assist::MailRefV1;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{one_line, spec};
use super::mail_drafts::{blocker, in_drafts};
use super::mail_read::{mail_gate, parse_ref};
use crate::mail::ask_drafts::{ask_load_draft, AskDraftChange};
use crate::mail::ask_files::{
    ask_attach_files, ask_fetch_files, ask_file_list, ask_file_size, ask_read_file, files_row,
};
use crate::mail::MailErrorV1;

const ATTACH: &str = "mail_attach";
const MAX_ACCOUNT: usize = 64;
const MAX_FOLDER: usize = 256;
const MAX_ID: usize = 64;
const STORE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

pub(super) const ROWS: &[Row] = &[Row {
    group: "mail_write",
    action: "attach",
    inner: "mail_attach",
    outside: true,
}];

pub(crate) struct MailFilesTools {
    app: tauri::AppHandle,
    store: Arc<zephium_store::SqliteStore>,
}

impl MailFilesTools {
    pub(crate) fn new(app: tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Self {
        Self { app, store }
    }
}

/// Where the files come from.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Origin {
    Mail { reference: MailRefV1, part: u32 },
    Download(DownloadId),
    Pick,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Plan {
    draft: MailRefV1,
    from: Origin,
}

fn present<'a>(args: &'a Value, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|value| !value.is_null())
}

/// Every key that does not belong to the source is refused, a path among them.
fn plan(tool: &str, args: &Value, outside: bool) -> Result<Plan, ToolRefusal> {
    if tool != ATTACH || !only_keys(args, &["draft", "from", "ref", "part", "download"]) {
        return Err(ToolRefusal::Invalid);
    }
    let draft = parse_ref(present(args, "draft").ok_or(ToolRefusal::Argument("draft"))?)?;
    let has = |key| present(args, key).is_some();
    let from = match present(args, "from").and_then(Value::as_str) {
        Some("mail") if !has("download") => Origin::Mail {
            reference: parse_ref(present(args, "ref").ok_or(ToolRefusal::Argument("ref"))?)?,
            part: present(args, "part")
                .and_then(Value::as_u64)
                .and_then(|part| u32::try_from(part).ok())
                .ok_or(ToolRefusal::Argument("part"))?,
        },
        Some("download") if !outside && !has("ref") && !has("part") => Origin::Download(
            present(args, "download")
                .and_then(Value::as_str)
                .filter(|id| id.len() <= MAX_ID)
                .and_then(DownloadId::parse)
                .ok_or(ToolRefusal::Argument("download"))?,
        ),
        Some("pick") if !has("ref") && !has("part") && !has("download") => Origin::Pick,
        Some("mail" | "pick") => return Err(ToolRefusal::Invalid),
        _ => return Err(ToolRefusal::Argument("from")),
    };
    Ok(Plan { draft, from })
}

fn live_check(request: &ToolRequest) -> Result<Plan, ToolRefusal> {
    mail_gate(
        crate::private_window::private_in_front(),
        crate::mail::ask_enabled(),
    )?;
    let outside = request.conversation.starts_with("mcp-");
    plan(&request.name, &request.args, outside)
}

fn refusal_of(error: MailErrorV1) -> ToolRefusal {
    match error {
        MailErrorV1::TooLarge => ToolRefusal::TooLarge,
        other => super::mail_read::refusal_of(other),
    }
}

fn card(subject: &str, to: &str, files: String) -> ToolPreview {
    ToolPreview {
        label: "Attach to a draft".to_owned(),
        rows: vec![
            ("To".to_owned(), one_line(to, 1_000)),
            ("Subject".to_owned(), one_line(subject, 200)),
            ("Attachments".to_owned(), files),
        ],
        body: None,
        items: 1,
    }
}

impl MailFilesTools {
    /// The path of a finished download of this profile.
    async fn download_path(
        &self,
        profile: ProfileId,
        id: DownloadId,
    ) -> Result<PathBuf, ToolRefusal> {
        let (send, receive) = tokio::sync::oneshot::channel();
        let asked = self.store.download_call(
            profile,
            DownloadStoreCall::Get(id),
            Box::new(move |reply| {
                let _ = send.send(reply);
            }),
        );
        if !asked {
            return Err(ToolRefusal::Unavailable);
        }
        match tokio::time::timeout(STORE_WAIT, receive).await {
            Ok(Ok(DownloadStoreReply::Record(record))) => record
                .filter(|record| record.state == DownloadState::Completed)
                .and_then(|record| record.destination)
                .ok_or(ToolRefusal::NotFound),
            _ => Err(ToolRefusal::Unavailable),
        }
    }

    /// The row of the files a card shows; the file window opens only in the run.
    async fn file_row(&self, profile: ProfileId, from: &Origin) -> Result<String, ToolRefusal> {
        Ok(match from {
            Origin::Mail { reference, part } => {
                let files = ask_fetch_files(
                    &reference.account,
                    &reference.folder,
                    reference.uid,
                    Some(*part),
                )
                .await
                .map_err(refusal_of)?;
                files_row(
                    &files
                        .into_iter()
                        .map(|file| (file.filename, file.data.len()))
                        .collect::<Vec<_>>(),
                )
            }
            Origin::Download(id) => {
                let path = self.download_path(profile, *id).await?;
                let file = tokio::task::spawn_blocking(move || ask_file_size(&path))
                    .await
                    .map_err(|_| ToolRefusal::Unavailable)?
                    .map_err(refusal_of)?;
                files_row(&[file])
            }
            Origin::Pick => "You choose them in the file window".to_owned(),
        })
    }

    async fn files(
        &self,
        profile: ProfileId,
        from: &Origin,
    ) -> Result<Vec<zephium_mail::model::OutgoingAttachment>, ToolRefusal> {
        let paths = match from {
            Origin::Mail { reference, part } => {
                return ask_fetch_files(
                    &reference.account,
                    &reference.folder,
                    reference.uid,
                    Some(*part),
                )
                .await
                .map_err(refusal_of);
            }
            Origin::Download(id) => vec![self.download_path(profile, *id).await?],
            Origin::Pick => {
                let app = self.app.clone();
                tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_files())
                    .await
                    .map_err(|_| ToolRefusal::Unavailable)?
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|picked| picked.into_path().ok())
                    .collect()
            }
        };
        tokio::task::spawn_blocking(move || {
            paths
                .iter()
                .map(|path| ask_read_file(path))
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|_| ToolRefusal::Unavailable)?
        .map_err(refusal_of)
    }

    async fn preview_of(&self, request: &ToolRequest) -> Result<ToolPreview, ToolRefusal> {
        let plan = live_check(request)?;
        in_drafts(&plan.draft).await?;
        let draft = ask_load_draft(&plan.draft.account, &plan.draft.folder, plan.draft.uid)
            .await
            .map_err(refusal_of)?;
        let header = &draft.body.header;
        let to = header
            .to
            .iter()
            .map(|a| a.email.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut card = card(
            &header.subject,
            &to,
            self.file_row(request.profile, &plan.from).await?,
        );
        let held = ask_file_list(&plan.draft.account, &plan.draft.folder, plan.draft.uid)
            .await
            .map_err(refusal_of)?;
        card.rows
            .push(("Already attached".to_owned(), files_row(&held)));
        if let Some(answer) = blocker(&draft, &AskDraftChange::default()) {
            card.rows.push(("Refused".to_owned(), answer.to_owned()));
            card.items = 0;
        }
        Ok(card)
    }

    async fn run_of(&self, request: &ToolRequest) -> Result<ToolOutput, ToolRefusal> {
        let plan = live_check(request)?;
        in_drafts(&plan.draft).await?;
        let done = |content: String| ToolOutput {
            content,
            undo: None,
        };
        let files = self.files(request.profile, &plan.from).await?;
        if files.is_empty() {
            return Ok(done("Nothing was chosen. Nothing was changed.".to_owned()));
        }
        let names = files
            .iter()
            .map(|file| one_line(&file.filename, 120))
            .collect::<Vec<_>>()
            .join(", ");
        let mut answer = None;
        let saved = ask_attach_files(
            &plan.draft.account,
            &plan.draft.folder,
            plan.draft.uid,
            files,
            |draft| {
                answer = blocker(draft, &AskDraftChange::default());
                answer.is_some()
            },
        )
        .await
        .map_err(refusal_of)?;
        Ok(done(if saved {
            format!("Done: attached {names}. The draft has a new number; list the drafts again.")
        } else {
            answer.unwrap_or("Nothing was changed.").to_owned()
        }))
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let message = json!({
        "type": "object",
        "properties": {
            "account": {"type": "string", "maxLength": MAX_ACCOUNT},
            "folder": {"type": "string", "maxLength": MAX_FOLDER},
            "uid": {"type": "integer", "minimum": 1}
        },
        "required": ["account", "folder", "uid"],
        "additionalProperties": false
    });
    vec![spec(
        ATTACH,
        "Attach files to a draft. from: mail (ref, part), download (id) or pick (the person chooses). No paths.",
        json!({
            "draft": message,
            "from": {"type": "string", "enum": ["mail", "download", "pick"]},
            "ref": message,
            "part": {"type": "integer", "minimum": 0},
            "download": {"type": "string", "maxLength": MAX_ID}
        }),
        &["draft", "from"],
        Source::Mail,
        Risk::Change,
    )]
}

impl AppTools for MailFilesTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(self.preview_of(request))
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(self.run_of(request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference() -> Value {
        json!({"account": "m1", "folder": "Drafts", "uid": 4})
    }

    fn args(extra: Value) -> Value {
        let mut args = json!({"draft": reference()});
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            args[key] = value;
        }
        args
    }

    #[test]
    fn good_calls_give_their_plan() {
        let mail = args(json!({"from": "mail", "ref": reference(), "part": 1}));
        assert!(matches!(
            plan(ATTACH, &mail, true).unwrap().from,
            Origin::Mail { part: 1, .. }
        ));
        let pick = args(json!({"from": "pick"}));
        assert_eq!(plan(ATTACH, &pick, true).unwrap().from, Origin::Pick);
        let id = DownloadId::generate().to_string();
        let download = args(json!({"from": "download", "download": id}));
        assert!(matches!(
            plan(ATTACH, &download, false).unwrap().from,
            Origin::Download(_)
        ));
        assert_eq!(
            plan(ATTACH, &download, true),
            Err(ToolRefusal::Argument("from")),
            "outside apps do not get downloads"
        );
    }

    #[test]
    fn a_path_and_missing_or_wrong_arguments_are_refused() {
        for (extra, refusal) in [
            (
                json!({"from": "pick", "path": "C:/x"}),
                ToolRefusal::Invalid,
            ),
            (
                json!({"from": "download", "download": "C:\\Users\\x\\a.pdf"}),
                ToolRefusal::Argument("download"),
            ),
            (json!({"from": "pick", "part": 1}), ToolRefusal::Invalid),
            (json!({}), ToolRefusal::Argument("from")),
            (json!({"from": "disk"}), ToolRefusal::Argument("from")),
            (json!({"from": "mail"}), ToolRefusal::Argument("ref")),
            (
                json!({"from": "mail", "ref": reference()}),
                ToolRefusal::Argument("part"),
            ),
            (
                json!({"from": "download"}),
                ToolRefusal::Argument("download"),
            ),
        ] {
            assert_eq!(
                plan(ATTACH, &args(extra.clone()), false),
                Err(refusal),
                "{extra}"
            );
        }
        assert_eq!(
            plan(ATTACH, &json!({"from": "pick"}), false),
            Err(ToolRefusal::Argument("draft"))
        );
    }
}
