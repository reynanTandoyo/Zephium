//! Fork (T-949): tab groups from privileged chrome.
//!
//! One command carries every group action of the sidebar and the tab menu.
//! Native names nothing for the person: the frame sends the (localized) name
//! of a new group. Every id is parsed here and checked again by the shell
//! against the focused profile and space.

use tauri::{Manager, State, WebviewWindow};
use zephium_app::{Command, GroupCommand, Handle, SpaceCommand};
use zephium_core::ids::ItemId;
use zephium_ipc::OperationAdmission;

/// Most tabs one request may name.
const MAX_GROUP_TABS: usize = 256;
/// Longest group name accepted at the edge, in bytes; the shell cuts it to a
/// shorter display length.
const MAX_GROUP_NAME_BYTES: usize = 512;

#[derive(Clone, Debug, serde::Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum TabGroupInputV1 {
    /// A group of these open tabs (one tab: "add tab to new group").
    Create {
        tabs: Vec<String>,
        name: String,
    },
    Rename {
        group: String,
        name: String,
    },
    /// Dissolves the group; its tabs stay.
    Ungroup {
        group: String,
    },
    /// Closes the group and its tabs.
    Close {
        group: String,
    },
    /// Into `group`, or out of its group when `group` is `None`.
    Move {
        tab: String,
        group: Option<String>,
        before: Option<String>,
    },
}

fn item(value: &str) -> Option<ItemId> {
    if value.len() > super::MAX_ITEM_ID_BYTES {
        return None;
    }
    ItemId::parse(value).filter(|id| id.to_string() == value)
}

fn optional(value: Option<&str>) -> Result<Option<ItemId>, ()> {
    match value {
        None => Ok(None),
        Some(value) => item(value).map(Some).ok_or(()),
    }
}

/// The shell command for one request, or `None` when any part is malformed or
/// over its bound. Nothing is dispatched for a request that is not whole.
fn group_command(input: TabGroupInputV1) -> Option<GroupCommand> {
    match input {
        TabGroupInputV1::Create { tabs, name } => {
            if tabs.is_empty() || tabs.len() > MAX_GROUP_TABS || name.len() > MAX_GROUP_NAME_BYTES {
                return None;
            }
            let tabs: Option<Vec<ItemId>> = tabs.iter().map(|tab| item(tab)).collect();
            Some(GroupCommand::Create { tabs: tabs?, name })
        }
        TabGroupInputV1::Rename { group, name } => {
            if name.len() > MAX_GROUP_NAME_BYTES {
                return None;
            }
            Some(GroupCommand::Rename {
                group: item(&group)?,
                name,
            })
        }
        TabGroupInputV1::Ungroup { group } => Some(GroupCommand::Ungroup(item(&group)?)),
        TabGroupInputV1::Close { group } => Some(GroupCommand::Close(item(&group)?)),
        TabGroupInputV1::Move { tab, group, before } => Some(GroupCommand::MoveTab {
            tab: item(&tab)?,
            group: optional(group.as_deref()).ok()?,
            before: optional(before.as_deref()).ok()?,
        }),
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) fn tab_groups_run(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    request: TabGroupInputV1,
) -> OperationAdmission {
    if !super::authorize(&caller, super::CallerPolicy::Main, "tab_groups_run")
        || super::shutdown_started(caller.app_handle())
    {
        return super::rejected_operation();
    }
    let Some(command) = group_command(request) else {
        return super::rejected_operation();
    };
    super::dispatch_operation(
        caller.app_handle(),
        &shell,
        Command::Space(Box::new(SpaceCommand::Group(command))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> String {
        ItemId::from(n).to_string()
    }

    #[test]
    fn a_whole_request_becomes_one_command() {
        let command = group_command(TabGroupInputV1::Create {
            tabs: vec![id(1), id(2)],
            name: "Work".into(),
        });
        assert_eq!(
            command,
            Some(GroupCommand::Create {
                tabs: vec![ItemId::from(1), ItemId::from(2)],
                name: "Work".into(),
            })
        );
        assert_eq!(
            group_command(TabGroupInputV1::Move {
                tab: id(1),
                group: None,
                before: Some(id(3)),
            }),
            Some(GroupCommand::MoveTab {
                tab: ItemId::from(1),
                group: None,
                before: Some(ItemId::from(3)),
            })
        );
    }

    #[test]
    fn a_malformed_or_oversized_request_dispatches_nothing() {
        let long = "x".repeat(MAX_GROUP_NAME_BYTES + 1);
        for request in [
            TabGroupInputV1::Create {
                tabs: vec![],
                name: "A".into(),
            },
            TabGroupInputV1::Create {
                tabs: vec![id(1), "not an id".into()],
                name: "A".into(),
            },
            TabGroupInputV1::Create {
                tabs: vec![id(1)],
                name: long.clone(),
            },
            TabGroupInputV1::Create {
                tabs: (0..=MAX_GROUP_TABS as u128).map(id).collect(),
                name: "A".into(),
            },
            TabGroupInputV1::Rename {
                group: id(1),
                name: long,
            },
            // The same id in lower case is not the canonical form.
            TabGroupInputV1::Ungroup {
                group: "01arz3ndektsv4rrffq69g5fav".into(),
            },
            TabGroupInputV1::Close {
                group: "x".repeat(200),
            },
            TabGroupInputV1::Move {
                tab: id(1),
                group: Some("nope".into()),
                before: None,
            },
            TabGroupInputV1::Move {
                tab: id(1),
                group: None,
                before: Some("nope".into()),
            },
        ] {
            assert_eq!(group_command(request.clone()), None, "{request:?}");
        }
    }
}
