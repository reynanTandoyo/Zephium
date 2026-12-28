//! The Zephium-app tools Ask Zephium may use, collected in one place. Each tool
//! family lives in its own adapter file next to this one and implements
//! [`AppTools`]; this registry combines them and is handed to the page-assist
//! service once at startup, so adding a tool never touches the service. The
//! service, not an adapter, decides whether a call may run
//! (`docs/fork-ask-zephium.md`, D6).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    AppTools, ToolOutput, ToolPreview, ToolRefusal, ToolRequest, ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;

use crate::mcp_server::tools::calendar::McpCalendarTools;
use crate::mcp_server::tools::invitation::McpInvitationTools;
use crate::mcp_server::tools::mail::{McpLabelTools, McpMailTools};
use crate::mcp_server::tools::mail_write::McpMailWriteTools;

mod app_views;
mod browser;
mod calendar_files;
mod calendar_guests;
mod calendar_more;
mod calendar_read;
mod calendar_series;
mod calendar_write;
pub(crate) mod common;
#[cfg(test)]
mod contract_tests;
mod data;
mod downloads;
mod mail_drafts;
mod mail_files;
mod mail_folders;
mod mail_later;
mod mail_more;
mod mail_org;
mod mail_people;
mod mail_read;
mod mail_rules;
mod mail_send;
mod notes;
mod page_tools;
mod pdf;
mod sandbox;
mod saved;
mod settings;
mod spaces;
mod tabs;

pub(crate) use tabs::restore_tabs;
mod tasks;

/// Every adapter, in the order they were registered. A tool name offered twice
/// belongs to the first adapter that offers it.
pub(crate) struct Composite {
    members: Vec<Arc<dyn AppTools>>,
    duplicate_logged: AtomicBool,
}

impl Composite {
    pub(crate) fn new(members: Vec<Arc<dyn AppTools>>) -> Self {
        Self {
            members,
            duplicate_logged: AtomicBool::new(false),
        }
    }

    /// The member that owns `name`: the first one whose specs list it.
    fn owner(&self, name: &str) -> Option<&Arc<dyn AppTools>> {
        self.members
            .iter()
            .find(|member| member.specs().iter().any(|spec| spec.def.name == name))
    }
}

impl AppTools for Composite {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut specs = Vec::new();
        for member in &self.members {
            for spec in member.specs() {
                if seen.insert(spec.def.name.clone()) {
                    specs.push(spec);
                } else if !self.duplicate_logged.swap(true, Ordering::Relaxed) {
                    // The name only: a tool name is a fixed identifier, never text
                    // from a page, a message or the model.
                    crate::write_diagnostic(format_args!(
                        "assist: tool name offered twice, the first is kept: {}",
                        spec.def.name
                    ));
                }
            }
        }
        specs
    }

    fn rows(&self) -> &'static [Row] {
        rows()
    }

    fn sending_account<'a>(&'a self, request: &'a ToolRequest) -> BoxFuture<'a, Option<String>> {
        match self.owner(&request.name) {
            Some(member) => member.sending_account(request),
            None => Box::pin(async { None }),
        }
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        match self.owner(&request.name) {
            Some(member) => member.preview(request),
            None => Box::pin(async { Err(ToolRefusal::Invalid) }),
        }
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        match self.owner(&request.name) {
            Some(member) => member.run(request),
            None => Box::pin(async { Err(ToolRefusal::Invalid) }),
        }
    }
}

/// The group rows of every adapter, in a fixed order. A row whose tool the
/// caller does not offer is skipped by `app_groups::offered`.
pub(crate) fn rows() -> &'static [Row] {
    static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
        [
            browser::ROWS,
            mail_read::ROWS,
            mail_org::ROWS,
            mail_send::ROWS,
            calendar_read::ROWS,
            calendar_write::ROWS,
            crate::mcp_server::tools::browse::ROWS,
            crate::mcp_server::tools::mail::ROWS,
            crate::mcp_server::tools::calendar::ROWS,
            crate::mcp_server::tools::invitation::ROWS,
            crate::mcp_server::tools::mail_write::ROWS,
            notes::ROWS,
            tasks::ROWS,
            settings::ROWS,
            data::ROWS,
            mail_folders::ROWS,
            mail_more::ROWS,
            mail_later::ROWS,
            mail_drafts::ROWS,
            mail_files::ROWS,
            mail_people::ROWS,
            mail_rules::ROWS,
            calendar_more::ROWS,
            calendar_series::ROWS,
            calendar_guests::ROWS,
            calendar_files::ROWS,
            tabs::ROWS,
            spaces::ROWS,
            saved::ROWS,
            downloads::ROWS,
            page_tools::ROWS,
            app_views::ROWS,
        ]
        .concat()
    });
    &ROWS
}

/// The adapters registered so far. Each adapter task adds one `mod x;` line
/// above and one `members.push(Arc::new(x::XTools::new(..)))` line here.
pub(crate) fn build(app: &tauri::AppHandle, store: Arc<zephium_store::SqliteStore>) -> Composite {
    // One line per adapter; `vec!` rather than `Vec::new` plus `push` so the
    // list needs no lint allowance.
    let members: Vec<Arc<dyn AppTools>> = vec![
        Arc::new(browser::BrowserTools::new(app.clone())),
        Arc::new(pdf::PdfTools),
        Arc::new(mail_read::MailReadTools),
        Arc::new(mail_org::MailOrgTools::new(app.clone())),
        // Before MailSendTools: the mail writing tools of AI apps own `mail_send`
        // and its drafts, replies and forwards, so Ask offers each name once (T-1336).
        Arc::new(McpMailWriteTools),
        Arc::new(mail_send::MailSendTools::new(app.clone())),
        Arc::new(calendar_read::CalendarReadTools::new(
            app.clone(),
            store.clone(),
        )),
        Arc::new(calendar_write::CalendarWriteTools::new(app.clone())),
        Arc::new(McpMailTools),
        Arc::new(McpLabelTools::new(app.clone())),
        Arc::new(McpCalendarTools::new(app.clone())),
        Arc::new(McpInvitationTools::new(app.clone())),
        Arc::new(notes::NotesTools::new(app.clone(), store.clone())),
        Arc::new(tasks::TasksTools::new(app.clone(), store.clone())),
        Arc::new(settings::SettingsTools::new(app.clone(), store.clone())),
        Arc::new(data::DataTools::new(app.clone(), store.clone())),
        Arc::new(mail_folders::MailFoldersTools::new(app.clone())),
        Arc::new(mail_more::MailMoreTools::new(app.clone())),
        Arc::new(mail_later::MailLaterTools::new(app.clone())),
        Arc::new(mail_drafts::MailDraftsTools::new(app.clone())),
        Arc::new(mail_files::MailFilesTools::new(app.clone(), store.clone())),
        Arc::new(mail_people::MailPeopleTools::new(app.clone())),
        Arc::new(mail_rules::MailRulesTools::new(app.clone())),
        Arc::new(calendar_more::CalendarMoreTools::new(app.clone())),
        Arc::new(calendar_series::CalendarSeriesTools::new(app.clone())),
        Arc::new(calendar_guests::CalendarGuestsTools::new(app.clone())),
        Arc::new(calendar_files::CalendarFilesTools::new(
            app.clone(),
            store.clone(),
        )),
        Arc::new(tabs::TabsTools::new(app.clone())),
        Arc::new(spaces::SpacesTools::new(app.clone())),
        Arc::new(saved::SavedTools::new(app.clone(), store.clone())),
        Arc::new(downloads::DownloadsTools::new(app.clone())),
        Arc::new(page_tools::PageTools::new(app.clone())),
        Arc::new(app_views::AppViewsTools::new(app.clone())),
        Arc::new(sandbox::SandboxTools::new(store)),
    ];
    Composite::new(members)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;
    use zephium_core::ids::ProfileId;
    use zephium_core::work::model::WorkModelTool;
    use zephium_work_composition::page_assist::app_tools::{Risk, Source};

    use super::*;

    /// A member that offers the given tool names and answers with its own tag.
    struct Member {
        tag: &'static str,
        names: Vec<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl Member {
        fn new(tag: &'static str, names: &[&'static str]) -> Arc<Self> {
            Arc::new(Self {
                tag,
                names: names.to_vec(),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl AppTools for Member {
        fn specs(&self) -> Vec<ToolSpec> {
            self.names
                .iter()
                .map(|name| ToolSpec {
                    def: WorkModelTool {
                        name: (*name).into(),
                        description: self.tag.into(),
                        schema: json!({"type": "object"}),
                        strict: true,
                    },
                    source: Source::Notes,
                    risk: Risk::Read,
                })
                .collect()
        }

        fn preview<'a>(
            &'a self,
            request: &'a ToolRequest,
        ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("preview:{}", request.name));
            let label = self.tag.to_owned();
            Box::pin(async move {
                Ok(ToolPreview {
                    label,
                    ..ToolPreview::default()
                })
            })
        }

        fn run<'a>(
            &'a self,
            request: &'a ToolRequest,
        ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("run:{}", request.name));
            let content = self.tag.to_owned();
            Box::pin(async move {
                Ok(ToolOutput {
                    content,
                    undo: None,
                })
            })
        }
    }

    fn request(name: &str) -> ToolRequest {
        ToolRequest {
            profile: ProfileId::from(1),
            space: "space-1".into(),
            conversation: "chat-1".into(),
            name: name.into(),
            args: json!({}),
            done: Default::default(),
            changed: Default::default(),
        }
    }

    fn composite(members: &[&Arc<Member>]) -> Composite {
        Composite::new(
            members
                .iter()
                .map(|member| Arc::clone(*member) as Arc<dyn AppTools>)
                .collect(),
        )
    }

    fn names(composite: &Composite) -> Vec<String> {
        composite
            .specs()
            .into_iter()
            .map(|spec| spec.def.name)
            .collect()
    }

    #[tokio::test]
    async fn a_tool_is_found_by_name_and_goes_to_its_own_member() {
        let notes = Member::new("notes", &["notes_read", "notes_edit"]);
        let tasks = Member::new("tasks", &["tasks_list"]);
        let all = composite(&[&notes, &tasks]);
        assert_eq!(names(&all), ["notes_read", "notes_edit", "tasks_list"]);
        let preview = all.preview(&request("tasks_list")).await.unwrap();
        assert_eq!(preview.label, "tasks");
        let output = all.run(&request("notes_edit")).await.unwrap();
        assert_eq!(output.content, "notes");
        assert_eq!(tasks.calls(), ["preview:tasks_list"]);
        assert_eq!(notes.calls(), ["run:notes_edit"]);
    }

    #[tokio::test]
    async fn a_name_offered_twice_keeps_the_first_member() {
        let first = Member::new("first", &["shared", "only_first"]);
        let second = Member::new("second", &["shared", "only_second"]);
        let all = composite(&[&first, &second]);
        assert_eq!(names(&all), ["shared", "only_first", "only_second"]);
        let kept = all.specs();
        assert_eq!(kept[0].def.description, "first");
        assert_eq!(all.run(&request("shared")).await.unwrap().content, "first");
        assert!(second.calls().is_empty(), "the duplicate never runs");
        assert_eq!(
            all.run(&request("only_second")).await.unwrap().content,
            "second"
        );
    }

    #[tokio::test]
    async fn an_unknown_name_is_refused_as_invalid_by_preview_and_run() {
        let notes = Member::new("notes", &["notes_read"]);
        let all = composite(&[&notes]);
        for name in ["", "unknown", "NOTES_READ", "notes_read ", "../notes_read"] {
            assert_eq!(
                all.preview(&request(name)).await,
                Err(ToolRefusal::Invalid),
                "{name:?}"
            );
            assert_eq!(
                all.run(&request(name)).await,
                Err(ToolRefusal::Invalid),
                "{name:?}"
            );
        }
        assert!(notes.calls().is_empty(), "no member was asked");
        let none = Composite::new(Vec::new());
        assert!(none.specs().is_empty());
        assert_eq!(
            none.run(&request("notes_read")).await,
            Err(ToolRefusal::Invalid)
        );
    }

    #[test]
    fn the_order_of_specs_is_stable_across_calls() {
        let first = Member::new("first", &["b_tool", "a_tool"]);
        let second = Member::new("second", &["c_tool", "a_tool"]);
        let all = composite(&[&first, &second]);
        let before = names(&all);
        assert_eq!(before, ["b_tool", "a_tool", "c_tool"]);
        for _ in 0..5 {
            assert_eq!(names(&all), before);
        }
    }

    /// Ask offers `mail_send` once. `build` needs the running app, so the test
    /// reads its source: the mail writing tools come before `MailSendTools`,
    /// which no longer declares the name (T-1336).
    #[test]
    fn mail_send_is_offered_once_by_the_mail_writing_tools() {
        let build = include_str!("mod.rs")
            .split("pub(crate) fn build(")
            .nth(1)
            .and_then(|rest| rest.split("Composite::new(members)").next())
            .expect("build");
        assert_eq!(build.matches("McpMailWriteTools").count(), 1, "one member");
        let writing = build.find("Arc::new(McpMailWriteTools),").expect("writing");
        let compose = build
            .find("mail_send::MailSendTools::new")
            .expect("compose");
        assert!(writing < compose, "the writing tools come first");
        assert!(
            !include_str!("mail_send.rs").contains("\"mail_send\";"),
            "mail_send.rs declares no mail_send name"
        );
    }

    /// The four MCP adapters that Ask Zephium brings too. `build` needs the
    /// running app, so the test reads its source, as the catalog tests do: each
    /// constructor is listed once, after `calendar_write`, and each of the six
    /// tool names is declared by exactly one of the adapter files.
    #[test]
    fn the_mcp_list_tools_are_offered_once_after_calendar_write() {
        let build = include_str!("mod.rs")
            .split("pub(crate) fn build(")
            .nth(1)
            .and_then(|rest| rest.split("Composite::new(members)").next())
            .expect("build");
        let calendar_write = build.find("calendar_write::").expect("calendar_write");
        for member in [
            "Arc::new(McpMailTools),",
            "Arc::new(McpLabelTools::new(app.clone())),",
            "Arc::new(McpCalendarTools::new(app.clone())),",
            "Arc::new(McpInvitationTools::new(app.clone())),",
        ] {
            assert_eq!(build.matches(member).count(), 1, "{member}");
            assert!(
                build.find(member).is_some_and(|at| at > calendar_write),
                "{member}"
            );
        }
        let adapters = [
            include_str!("../mcp_server/tools/mail.rs"),
            include_str!("../mcp_server/tools/calendar.rs"),
            include_str!("../mcp_server/tools/invitation.rs"),
        ];
        for name in [
            "mail_accounts",
            "mail_folders",
            "mail_list",
            "mail_label",
            "calendar_calendars",
            "mail_invitation",
        ] {
            let quoted = format!("\"{name}\";");
            let declared = adapters
                .iter()
                .flat_map(|source| source.lines())
                .filter(|line| line.contains(&quoted))
                .count();
            assert_eq!(declared, 1, "{name}");
        }
    }
}
