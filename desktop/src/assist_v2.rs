//! The chat-tab commands of Ask Zephium v2: the snapshot of the open chats, tab
//! selection and closing, the per-chat permission mode and manual compaction.
//! Admission lives here (caller, closed ids, exact mode names, private window);
//! the decisions belong to the page-assist service in `zephium-work-composition`
//! (`docs/fork-ask-zephium.md`). The frame only asks; it never decides.
use super::*;
use zephium_ipc::page_assist::*;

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
        .chats(&space))
}

/// Undoes a reversible Ask Change tool action by its opaque undo id.
/// Refuses in a private window, for invalid ids, or on replay/unknown ids.
#[tauri::command]
#[specta::specta]
#[allow(dead_code)]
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
    let _ = with_service!(false, |_service| {
        // Wired to UndoExecutor once Change tools emit undo ids into the session.
        false
    });
    false
}

#[cfg(test)]
mod tests {
    use super::*;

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
