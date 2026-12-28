//! Tools for downloads (`docs/fork-ai-tools.md`): pause, resume, cancel and show
//! one download by the id `downloads_list` prints. Each call goes to the shell
//! through `crate::download_send`, the function the downloads page uses, so the
//! same checks apply to both. Never offered: opening a downloaded file, keeping a
//! file held as dangerous, and starting a download from an address.

use serde_json::{json, Value};
use zephium_core::downloads::{
    canonical_id, DownloadCall, DownloadError, DownloadResponse, MAX_DOWNLOAD_PAGE,
};
use zephium_core::ids::ProfileId;
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use super::common::{one_line, private_now, spec};

const PAUSE: &str = "download_pause";
const RESUME: &str = "download_resume";
const CANCEL: &str = "download_cancel";
const SHOW: &str = "download_show";
/// Longest download id the tools accept, in bytes; a canonical id is 26.
const MAX_ID: usize = 64;
/// Longest file name on a card, in characters.
const NAME_CHARS: usize = 80;

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "browser_manage",
        action: "pause_download",
        inner: "download_pause",
        outside: false,
    },
    Row {
        group: "browser_manage",
        action: "resume_download",
        inner: "download_resume",
        outside: false,
    },
    Row {
        group: "browser_manage",
        action: "cancel_download",
        inner: "download_cancel",
        outside: false,
    },
    Row {
        group: "browser_manage",
        action: "show_download",
        inner: "download_show",
        outside: false,
    },
];

pub(crate) struct DownloadsTools {
    app: tauri::AppHandle,
}

impl DownloadsTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }

    /// The file name and site of a download, when the shell lists it among the
    /// newest. Only for the card: a download that is not listed shows no rows.
    async fn card_rows(&self, profile: ProfileId, id: &str) -> Vec<(String, String)> {
        let call = DownloadCall::List {
            before: None,
            limit: MAX_DOWNLOAD_PAGE,
        };
        match crate::download_send(&self.app, profile, call).await {
            DownloadResponse::Page { entries, .. } => entries
                .into_iter()
                .find(|entry| entry.id == id)
                .map(|entry| {
                    vec![
                        ("File".to_owned(), one_line(&entry.filename, NAME_CHARS)),
                        ("Site".to_owned(), site_of(&entry.source)),
                    ]
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }
}

/// The host of a download's address, without a leading `www.`.
fn site_of(source: &str) -> String {
    zephium_app::work_sites::host_of(source)
        .map(|host| host.trim_start_matches("www.").to_owned())
        .unwrap_or_default()
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    let id = json!({"type": "string", "maxLength": MAX_ID});
    vec![
        spec(
            PAUSE,
            "Pause a download that is running. Give the id that downloads_list printed.",
            json!({"id": id.clone()}),
            &["id"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            RESUME,
            "Resume a paused download. Give the id that downloads_list printed.",
            json!({"id": id.clone()}),
            &["id"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            CANCEL,
            "Cancel a download that is still running. Give the id that downloads_list printed.",
            json!({"id": id.clone()}),
            &["id"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            SHOW,
            "Show a finished download in its folder. Give the id that downloads_list printed.",
            json!({"id": id}),
            &["id"],
            Source::Browser,
            Risk::Change,
        ),
    ]
}

/// What a checked call does. Read again in the run, never kept from the preview.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Pause,
    Resume,
    Cancel,
    Show,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Pause => "Pause a download",
            Self::Resume => "Resume a download",
            Self::Cancel => "Cancel a download",
            Self::Show => "Show a download in its folder",
        }
    }

    fn said(self) -> &'static str {
        match self {
            Self::Pause => "Asked to pause the download.",
            Self::Resume => "Asked to resume the download.",
            Self::Cancel => "Asked to cancel the download.",
            Self::Show => "Asked to show the download in its folder.",
        }
    }

    /// The same call the downloads page makes for this action.
    fn call(self, id: String) -> DownloadCall {
        match self {
            Self::Pause => DownloadCall::Pause { id },
            Self::Resume => DownloadCall::Resume { id },
            Self::Cancel => DownloadCall::Cancel { id },
            Self::Show => DownloadCall::Reveal { id },
        }
    }
}

/// Validates a call without touching the shell: a known tool name and exactly
/// one canonical download id.
fn checked(tool: &str, args: &Value) -> Result<(Action, String), ToolRefusal> {
    let action = match tool {
        PAUSE => Action::Pause,
        RESUME => Action::Resume,
        CANCEL => Action::Cancel,
        SHOW => Action::Show,
        _ => return Err(ToolRefusal::Invalid),
    };
    if !only_keys(args, &["id"]) {
        return Err(ToolRefusal::Invalid);
    }
    let id = str_arg(args, "id", MAX_ID)
        .filter(|id| canonical_id(id))
        .ok_or(ToolRefusal::Argument("id"))?;
    Ok((action, id))
}

/// The card of a checked call: a fixed name and one change.
fn plan(action: Action) -> ToolPreview {
    ToolPreview {
        label: action.label().to_owned(),
        items: 1,
        ..Default::default()
    }
}

/// The answer to a call the shell has handled. Admission is not success, so an
/// accepted call is only said to be asked for.
fn answer(response: DownloadResponse, said: &str) -> Result<ToolOutput, ToolRefusal> {
    match response {
        DownloadResponse::Accepted => Ok(ToolOutput {
            content: said.to_owned(),
            // `page_assist/undo.rs` has no entry that puts a download back.
            undo: None,
        }),
        // The shell refuses an id it does not hold, or one that cannot take
        // this action now (a finished download cannot be paused).
        DownloadResponse::Error {
            error: DownloadError::Invalid | DownloadError::MissingFile,
        } => Err(ToolRefusal::NotFound),
        _ => Err(ToolRefusal::Unavailable),
    }
}

impl AppTools for DownloadsTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let (action, id) = checked(&request.name, &request.args)?;
            let mut preview = plan(action);
            preview.rows = self.card_rows(request.profile, &id).await;
            Ok(preview)
        })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            private_now()?;
            let (action, id) = checked(&request.name, &request.args)?;
            let response = crate::download_send(&self.app, request.profile, action.call(id)).await;
            answer(response, action.said())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> String {
        zephium_core::ids::DownloadId::generate().to_string()
    }

    #[test]
    fn a_call_names_exactly_one_canonical_download_id() {
        let good = id();
        for tool in [PAUSE, RESUME, CANCEL, SHOW] {
            assert!(checked(tool, &json!({"id": good})).is_ok(), "{tool}");
            for (bad, refusal) in [
                (json!({}), ToolRefusal::Argument("id")),
                (json!({"id": null}), ToolRefusal::Argument("id")),
                (json!({"id": ""}), ToolRefusal::Argument("id")),
                (json!({"id": 7}), ToolRefusal::Argument("id")),
                (json!({"id": "../../file"}), ToolRefusal::Argument("id")),
                (json!({"id": "not-an-id"}), ToolRefusal::Argument("id")),
                (json!({"id": "a".repeat(65)}), ToolRefusal::Argument("id")),
                (json!({"id": good, "path": "C:\\"}), ToolRefusal::Invalid),
            ] {
                assert_eq!(
                    checked(tool, &bad).map(|_| ()),
                    Err(refusal),
                    "{tool} {bad}"
                );
            }
            assert_eq!(
                checked(tool, &Value::Null).map(|_| ()),
                Err(ToolRefusal::Invalid)
            );
        }
    }

    #[test]
    fn a_good_call_plans_one_change_with_its_label() {
        let good = id();
        for (tool, label) in [
            (PAUSE, "Pause a download"),
            (RESUME, "Resume a download"),
            (CANCEL, "Cancel a download"),
            (SHOW, "Show a download in its folder"),
        ] {
            let (action, parsed) = checked(tool, &json!({"id": good})).unwrap();
            assert_eq!(parsed, good);
            let preview = plan(action);
            assert_eq!(preview.label, label);
            assert_eq!(preview.items, 1);
            assert!(preview.rows.is_empty());
        }
    }

    #[test]
    fn each_tool_sends_the_call_the_downloads_page_sends() {
        let good = id();
        assert!(matches!(
            Action::Pause.call(good.clone()),
            DownloadCall::Pause { id } if id == good
        ));
        assert!(matches!(
            Action::Resume.call(good.clone()),
            DownloadCall::Resume { id } if id == good
        ));
        assert!(matches!(
            Action::Cancel.call(good.clone()),
            DownloadCall::Cancel { id } if id == good
        ));
        assert!(matches!(
            Action::Show.call(good.clone()),
            DownloadCall::Reveal { id } if id == good
        ));
        for action in [Action::Pause, Action::Resume, Action::Cancel, Action::Show] {
            assert!(action.call(good.clone()).validate(), "{action:?}");
        }
    }

    #[test]
    fn the_tools_are_changes_on_the_browser_and_take_one_id() {
        let seen: Vec<_> = tool_specs()
            .iter()
            .map(|tool| (tool.def.name.clone(), tool.source, tool.risk))
            .collect();
        assert_eq!(
            seen,
            [
                (PAUSE.to_owned(), Source::Browser, Risk::Change),
                (RESUME.to_owned(), Source::Browser, Risk::Change),
                (CANCEL.to_owned(), Source::Browser, Risk::Change),
                (SHOW.to_owned(), Source::Browser, Risk::Change),
            ]
        );
        for tool in tool_specs() {
            assert_eq!(tool.def.schema["additionalProperties"], json!(false));
            assert_eq!(tool.def.schema["required"], json!(["id"]));
        }
    }

    #[test]
    fn every_row_names_a_tool_this_file_offers_in_the_browser_group_and_is_not_outside() {
        let names: Vec<String> = tool_specs().into_iter().map(|tool| tool.def.name).collect();
        assert_eq!(ROWS.len(), names.len());
        for row in ROWS {
            assert!(names.iter().any(|name| name == row.inner), "{}", row.inner);
            assert_eq!(row.group, "browser_manage", "{}", row.inner);
            assert!(!row.outside, "{}", row.inner);
        }
    }

    #[test]
    fn opening_keeping_and_starting_are_never_offered() {
        for tool in [
            "download_open",
            "download_keep",
            "download_discard",
            "download_start",
        ] {
            assert!(checked(tool, &json!({"id": id()})).is_err(), "{tool}");
            assert!(
                tool_specs().iter().all(|spec| spec.def.name != tool),
                "{tool}"
            );
        }
    }

    #[test]
    fn the_shell_replies_become_an_answer_or_a_closed_refusal() {
        assert_eq!(
            answer(DownloadResponse::Accepted, "Asked to pause the download."),
            Ok(ToolOutput {
                content: "Asked to pause the download.".to_owned(),
                undo: None,
            })
        );
        for (error, refusal) in [
            (DownloadError::Invalid, ToolRefusal::NotFound),
            (DownloadError::MissingFile, ToolRefusal::NotFound),
            (DownloadError::Unavailable, ToolRefusal::Unavailable),
            (DownloadError::Capacity, ToolRefusal::Unavailable),
        ] {
            assert_eq!(
                answer(DownloadResponse::Error { error }, "x"),
                Err(refusal),
                "{error:?}"
            );
        }
        assert_eq!(
            answer(DownloadResponse::Applied, "x"),
            Err(ToolRefusal::Unavailable)
        );
    }

    #[test]
    fn a_card_shows_the_site_without_its_www_part() {
        assert_eq!(site_of("https://www.example.com"), "example.com");
        assert_eq!(site_of("https://files.example.com"), "files.example.com");
    }
}
