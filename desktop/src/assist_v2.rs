//! The chat-tab commands of Ask Zephium v2: the snapshot of the open chats, tab
//! selection and closing, the per-chat permission mode and manual compaction.
//! Admission lives here (caller, closed ids, exact mode names, private window);
//! the decisions belong to the page-assist service in `zephium-work-composition`
//! (`docs/fork-ask-zephium.md`). The frame only asks; it never decides.
use super::*;
#[cfg(feature = "work-product")]
use zephium_core::bookmarks::{BookmarkReply, BookmarkRequest};
use zephium_ipc::page_assist::*;
#[cfg(feature = "work-product")]
use zephium_work_composition::page_assist::undo::{BookmarkPlace, RemovedBookmark};

/// The answer of `page_assist_compact`: done, or the reason it was not.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, specta::Type)]
#[serde(deny_unknown_fields)]
pub(crate) struct PageAssistCompactV1 {
    pub(crate) ok: bool,
    pub(crate) fault: Option<PageAssistFaultV1>,
}

impl PageAssistCompactV1 {
    fn refused(fault: PageAssistFaultV1) -> Self {
        Self {
            ok: false,
            fault: Some(fault),
        }
    }
}

macro_rules! with_service {
    ($none:expr, |$service:ident| $body:expr) => {{
        #[cfg(feature = "work-product")]
        {
            match crate::page_assist::service() {
                Some($service) => $body,
                None => $none,
            }
        }
        #[cfg(not(feature = "work-product"))]
        {
            $none
        }
    }};
}

/// A Space id and a chat id, both closed.
fn ids_admitted(space: &str, conversation: &str) -> bool {
    crate::page_assist::valid_space(space) && crate::page_assist::valid_id(conversation)
}

/// Whether `mode` may reach the service: only outside a private window and
/// only the exact names `always_ask` and `always_allow`.
fn mode_admitted(private: bool, mode: &str) -> bool {
    !private && matches!(mode, "always_ask" | "always_allow")
}

/// Whether a tab command may reach the service.
fn tab_admitted(private: bool, space: &str, conversation: &str) -> bool {
    !private && ids_admitted(space, conversation)
}

/// Shows an open chat tab of the Space.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_tab_select(
    caller: WebviewWindow,
    space: String,
    conversation: String,
) -> bool {
    crate::page_assist::allowed(&caller, "page_assist_tab_select")
        && tab_admitted(
            crate::private_window::private_in_front(),
            &space,
            &conversation,
        )
        && with_service!(false, |service| service.select_tab(&space, &conversation))
}

/// Closes a chat tab; the chat stays saved and can be reopened from history.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_tab_close(
    caller: WebviewWindow,
    space: String,
    conversation: String,
) -> bool {
    crate::page_assist::allowed(&caller, "page_assist_tab_close")
        && tab_admitted(
            crate::private_window::private_in_front(),
            &space,
            &conversation,
        )
        && with_service!(false, |service| service.close_tab(&space, &conversation))
}

/// Sets a chat's permission mode: exactly `always_ask` or `always_allow`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_permission(
    caller: WebviewWindow,
    space: String,
    conversation: String,
    mode: String,
) -> bool {
    crate::page_assist::allowed(&caller, "page_assist_permission")
        && ids_admitted(&space, &conversation)
        && mode_admitted(crate::private_window::private_in_front(), &mode)
        && with_service!(false, |service| service.set_permission(
            &space,
            &conversation,
            &mode
        ))
}

/// Compacts a chat now: the older exchanges become one summary.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_compact(
    caller: WebviewWindow,
    space: String,
    conversation: String,
) -> PageAssistCompactV1 {
    if !crate::page_assist::allowed(&caller, "page_assist_compact")
        || !ids_admitted(&space, &conversation)
    {
        return PageAssistCompactV1::refused(PageAssistFaultV1::Invalid);
    }
    if crate::private_window::private_in_front() {
        return PageAssistCompactV1::refused(PageAssistFaultV1::Private);
    }
    with_service!(
        PageAssistCompactV1::refused(PageAssistFaultV1::Unavailable),
        |service| match service.compact(&space, &conversation).await {
            Ok(()) => PageAssistCompactV1 {
                ok: true,
                fault: None,
            },
            Err(fault) => PageAssistCompactV1::refused(fault),
        }
    )
}

/// The open chat tabs of the Space with the active chat's mode and context.
/// Empty while a private window is in front or without a service.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_chats(caller: WebviewWindow, space: String) -> PageAssistChatsV1 {
    if !crate::page_assist::allowed(&caller, "page_assist_chats")
        || !crate::page_assist::valid_space(&space)
        || crate::private_window::private_in_front()
    {
        return PageAssistChatsV1::default();
    }
    with_service!(PageAssistChatsV1::default(), |service| service
        .chats(&space)
        .await)
}

/// Undoes a reversible Ask Change tool action by its opaque undo id.
/// Refuses in a private window, for invalid ids, or on replay/unknown ids.
#[tauri::command]
#[specta::specta]
pub(crate) async fn assist_undo_change(
    caller: WebviewWindow,
    space: String,
    conversation: String,
    undo_id: String,
) -> bool {
    if !crate::page_assist::allowed(&caller, "assist_undo_change")
        || !tab_admitted(
            crate::private_window::private_in_front(),
            &space,
            &conversation,
        )
        || !crate::page_assist::valid_id(&undo_id)
    {
        return false;
    }
    with_service!(false, |service| {
        let Some(profile) = service.profile_of(&conversation) else {
            return false;
        };
        let app = caller.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move || {
            let executor = undo::Executor { app, profile };
            service
                .undo_change(&conversation, &undo_id, &executor)
                .is_ok()
        })
        .await
        .unwrap_or(false)
    })
}

/// Puts calendar changes back, for Ask and for outside AI apps. The work is in
/// `assist_tools::calendar_write`, which implements `CalendarRestorer` for it.
#[cfg(feature = "work-product")]
pub(crate) struct CalendarUndoHost(pub(crate) tauri::AppHandle);

/// The folder a bookmark goes back into: `parent` while it is still a folder,
/// else the top folder, which is logged.
#[cfg(feature = "work-product")]
fn folder_still_there(
    ask: &mut impl FnMut(BookmarkRequest) -> BookmarkReply,
    parent: Option<i64>,
) -> Option<i64> {
    let id = parent?;
    let there = matches!(
        ask(BookmarkRequest::Entries { ids: vec![id] }),
        BookmarkReply::Entries(entries) if entries.iter().any(|e| e.id == id && e.url.is_none())
    );
    if !there {
        crate::write_diagnostic(format_args!("bookmarks: undo folder=gone place=top"));
    }
    there.then_some(id)
}

/// Makes a removed bookmark again, for Ask and for outside AI apps.
#[cfg(feature = "work-product")]
pub(crate) fn restore_bookmark(
    mut ask: impl FnMut(BookmarkRequest) -> BookmarkReply,
    removed: &RemovedBookmark,
) -> bool {
    let parent = folder_still_there(&mut ask, removed.parent);
    // The old place only means something in the old folder.
    let index = (parent == removed.parent).then_some(removed.index);
    matches!(
        ask(BookmarkRequest::Create {
            parent,
            index,
            title: removed.title.clone(),
            url: Some(removed.url.clone()),
        }),
        BookmarkReply::Entries(_)
    )
}

/// Moves bookmarks back, the last moved first, so each old place fits again.
#[cfg(feature = "work-product")]
pub(crate) fn move_bookmarks_back(
    mut ask: impl FnMut(BookmarkRequest) -> BookmarkReply,
    moved: &[BookmarkPlace],
) -> bool {
    let mut all = true;
    for &(id, before, index) in moved.iter().rev() {
        let parent = folder_still_there(&mut ask, before);
        let index = if parent == before { index } else { u32::MAX };
        all &= matches!(
            ask(BookmarkRequest::Move { id, parent, index }),
            BookmarkReply::Done
        );
    }
    all
}

/// Puts back what an Ask tool changed, through the same shell and store calls
/// the tools use. Blocking: run it off the async runtime.
#[cfg(feature = "work-product")]
mod undo {
    use std::time::Duration;

    use tauri::Manager as _;
    use zephium_core::bookmarks::{BookmarkReply, BookmarkRequest};
    use zephium_core::ids::{ItemId, ProfileId, SpaceId};
    use zephium_core::notes::{NoteCall, NoteResponse};
    use zephium_core::ports::store::Store as _;
    use zephium_core::resources::{
        ResourceCall, ResourceCommand, ResourceIntent, ResourceResponse,
    };
    use zephium_work_composition::page_assist::undo::{
        BookmarkPlace, CalendarBefore, CalendarCreated, CalendarRestorer as _, MailFlags,
        MovedMail, RemovedBookmark, TabLayout, UndoExecutor,
    };

    use crate::mail::AskOrg;

    const WAIT: Duration = Duration::from_secs(8);

    /// A request id no other write of this run uses.
    fn request_id() -> Option<String> {
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Some(format!("undo-{hex}"))
    }

    pub(super) struct Executor {
        pub(super) app: tauri::AppHandle,
        pub(super) profile: ProfileId,
    }

    impl Executor {
        fn shell(&self) -> zephium_app::Handle {
            self.app.state::<zephium_app::Handle>().inner().clone()
        }

        fn resource(&self, call: ResourceCall) -> Option<ResourceResponse> {
            if !call.validate() {
                return None;
            }
            let reply = self
                .shell()
                .resource_call(self.profile, call)
                .recv_timeout(WAIT)
                .ok()?;
            (reply.profile == Some(self.profile.to_string())).then_some(reply.response)
        }
    }

    impl Executor {
        /// Runs bookmark requests, then has an open panel read its list again.
        fn bookmarks(
            &self,
            work: impl FnOnce(&mut dyn FnMut(BookmarkRequest) -> BookmarkReply) -> bool,
        ) -> bool {
            let Some(store) = crate::page_assist::store() else {
                return false;
            };
            let done = work(&mut |request| store.bookmarks(self.profile, request));
            // A failed step may still have written something.
            crate::announce_saved(&self.app, "bookmarks");
            done
        }
    }

    impl UndoExecutor for Executor {
        fn restore_setting(&self, key: &str, previous: Option<&str>) -> bool {
            previous.is_some_and(|value| crate::apply_preference(&self.app, key, value))
        }

        fn delete_bookmark(&self, id: &str) -> bool {
            let Ok(id) = id.parse() else {
                return false;
            };
            self.bookmarks(|ask| matches!(ask(BookmarkRequest::Remove { id }), BookmarkReply::Done))
        }

        fn restore_bookmark(&self, removed: &RemovedBookmark) -> bool {
            self.bookmarks(|ask| super::restore_bookmark(ask, removed))
        }

        fn rename_bookmark(&self, id: i64, title: &str) -> bool {
            let title = title.to_owned();
            self.bookmarks(|ask| {
                matches!(
                    ask(BookmarkRequest::Rename { id, title }),
                    BookmarkReply::Done
                )
            })
        }

        fn move_bookmarks_back(&self, moved: &[BookmarkPlace]) -> bool {
            self.bookmarks(|ask| super::move_bookmarks_back(ask, moved))
        }

        /// To the trash, from where the person can still take it back.
        fn delete_note(&self, id: &str) -> bool {
            let call = NoteCall::Trash { id: id.to_owned() };
            if !call.validate() {
                return false;
            }
            self.shell()
                .note_call(self.profile, call)
                .recv_timeout(WAIT)
                .is_ok_and(|reply| {
                    reply.profile == Some(self.profile.to_string())
                        && !matches!(reply.response, NoteResponse::Error { .. })
                })
        }

        /// To the trash, from where the person can still take it back.
        fn delete_task(&self, id: &str) -> bool {
            let Some(ResourceResponse::Record { record }) =
                self.resource(ResourceCall::Get { id: id.to_owned() })
            else {
                return false;
            };
            let Some(request_id) = request_id() else {
                return false;
            };
            let command = Box::new(ResourceCommand {
                version: 1,
                request_id,
                intent: ResourceIntent::Trash {
                    id: id.to_owned(),
                    expected_revision: record.revision,
                },
            });
            matches!(
                self.resource(ResourceCall::Mutate { command }),
                Some(ResourceResponse::Applied { .. })
            )
        }

        fn restore_note(&self, id: &str) -> bool {
            let call = NoteCall::Restore { id: id.to_owned() };
            if !call.validate() {
                return false;
            }
            self.shell()
                .note_call(self.profile, call)
                .recv_timeout(WAIT)
                .is_ok_and(|reply| {
                    reply.profile == Some(self.profile.to_string())
                        && !matches!(reply.response, NoteResponse::Error { .. })
                })
        }

        fn restore_task(&self, id: &str) -> bool {
            let Some(ResourceResponse::Record { record }) =
                self.resource(ResourceCall::Get { id: id.to_owned() })
            else {
                return false;
            };
            let Some(request_id) = request_id() else {
                return false;
            };
            let command = Box::new(ResourceCommand {
                version: 1,
                request_id,
                intent: ResourceIntent::Restore {
                    id: id.to_owned(),
                    expected_revision: record.revision,
                },
            });
            matches!(
                self.resource(ResourceCall::Mutate { command }),
                Some(ResourceResponse::Applied { .. })
            )
        }

        fn move_mail_back(&self, moves: &[MovedMail]) -> bool {
            tauri::async_runtime::block_on(async {
                let (mut back, mut all) = (0, 0);
                for moved in moves {
                    all += moved.places.len();
                    back += crate::mail::ask_tools::ask_move_back(
                        &self.app,
                        &moved.account,
                        &moved.from,
                        &moved.to,
                        &moved.places,
                    )
                    .await;
                }
                back == all
            })
        }

        fn restore_mail_flags(&self, flags: &[MailFlags]) -> bool {
            tauri::async_runtime::block_on(async {
                let mut ok = true;
                for marked in flags {
                    let action = if marked.flagged {
                        AskOrg::Flag(marked.before)
                    } else {
                        AskOrg::MarkRead(marked.before)
                    };
                    for part in marked.uids.chunks(crate::mcp_server::tools::mail::PART) {
                        ok &= crate::mail::ask_organize(
                            &self.app,
                            &marked.account,
                            &marked.folder,
                            part,
                            &action,
                        )
                        .await
                        .is_ok();
                    }
                }
                ok
            })
        }

        fn restore_tabs(&self, layout: &TabLayout) -> bool {
            tauri::async_runtime::block_on(crate::assist_tools::restore_tabs(
                &self.app,
                self.profile,
                layout,
            ))
            .is_some()
        }

        fn restore_calendar(&self, delete: &[CalendarCreated], restore: &[CalendarBefore]) -> bool {
            let host = super::CalendarUndoHost(self.app.clone());
            tauri::async_runtime::block_on(host.restore_calendar(delete, restore))
        }

        fn focus_tab(&self, tab_id: &str) -> bool {
            let Some(row) = crate::page_assist::all_tabs(&self.profile)
                .into_iter()
                .find(|row| row.id == tab_id)
            else {
                return false;
            };
            let (Some(tab), Some(space)) = (ItemId::parse(tab_id), SpaceId::parse(&row.space))
            else {
                return false;
            };
            let shell = self.app.state::<zephium_app::Handle>();
            [
                zephium_app::Command::Space(Box::new(zephium_app::SpaceCommand::Switch(space))),
                zephium_app::Command::Activate(tab),
            ]
            .into_iter()
            .all(|command| crate::dispatch_operation(&self.app, &shell, command).accepted)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "work-product")]
    use zephium_core::bookmarks::BookmarkFailure;

    #[cfg(feature = "work-product")]
    #[test]
    fn a_bookmark_of_a_gone_folder_comes_back_in_the_top_folder() {
        let removed = RemovedBookmark {
            title: "T".into(),
            url: "https://example.com/".into(),
            parent: Some(9),
            index: 2,
        };
        let mut asked = Vec::new();
        let ok = restore_bookmark(
            |request| {
                asked.push(request.clone());
                match request {
                    BookmarkRequest::Entries { .. } => {
                        BookmarkReply::Failed(BookmarkFailure::Missing)
                    }
                    _ => BookmarkReply::Entries(Vec::new()),
                }
            },
            &removed,
        );
        assert!(ok);
        assert!(matches!(
            asked.last(),
            Some(BookmarkRequest::Create {
                parent: None,
                index: None,
                ..
            })
        ));
        let mut moves = Vec::new();
        assert!(move_bookmarks_back(
            |request| match request {
                BookmarkRequest::Entries { .. } => {
                    BookmarkReply::Failed(BookmarkFailure::Missing)
                }
                other => {
                    moves.push(other);
                    BookmarkReply::Done
                }
            },
            &[(1, Some(9), 0), (2, None, 1)],
        ));
        assert_eq!(
            moves,
            [
                BookmarkRequest::Move {
                    id: 2,
                    parent: None,
                    index: 1
                },
                BookmarkRequest::Move {
                    id: 1,
                    parent: None,
                    index: u32::MAX
                },
            ]
        );
    }

    #[test]
    fn only_the_two_exact_mode_names_are_admitted_and_never_in_a_private_window() {
        assert!(mode_admitted(false, "always_ask"));
        assert!(mode_admitted(false, "always_allow"));
        assert!(!mode_admitted(true, "always_ask"));
        assert!(!mode_admitted(true, "always_allow"));
        for bad in [
            "ALWAYS_ALLOW",
            "Always_Ask",
            "",
            "allow",
            "ask",
            "always_allow ",
            " always_ask",
            "always_allow\n",
            "always-allow",
        ] {
            assert!(!mode_admitted(false, bad), "{bad:?}");
        }
        assert!(!mode_admitted(false, &"a".repeat(10 * 1024)));
        assert!(!mode_admitted(
            false,
            &format!("always_allow{}", "x".repeat(10 * 1024))
        ));
    }

    #[test]
    fn ids_must_be_closed_and_bounded() {
        assert!(ids_admitted("space-1", "chat-1.abc"));
        assert!(ids_admitted(&"a".repeat(64), &"b".repeat(64)));
        for bad in ["", "a/b", "a\\b", "a b", "..\\x", "a%2f", "é"] {
            assert!(!ids_admitted(bad, "chat-1"), "space {bad:?}");
            assert!(!ids_admitted("space-1", bad), "chat {bad:?}");
        }
        assert!(!ids_admitted(&"a".repeat(65), "chat-1"));
        assert!(!ids_admitted("space-1", &"a".repeat(65)));
    }

    #[test]
    fn a_private_window_refuses_every_tab_command() {
        assert!(tab_admitted(false, "space-1", "chat-1"));
        assert!(!tab_admitted(true, "space-1", "chat-1"));
        assert!(!tab_admitted(false, "a/b", "chat-1"));
        assert!(!tab_admitted(false, "space-1", ""));
    }

    #[test]
    fn a_refusal_names_its_fault_and_is_not_ok() {
        let refused = PageAssistCompactV1::refused(PageAssistFaultV1::Private);
        assert!(!refused.ok);
        assert_eq!(refused.fault, Some(PageAssistFaultV1::Private));
    }
}
