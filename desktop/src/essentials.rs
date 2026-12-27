//! Fork (T-1302): Essentials edit and add from privileged chrome.
//!
//! Two commands carry the Essentials edit window and the add of a new
//! Essential. The frame names an Essential by its id and sends its new own
//! name and start page; the shell checks the id against the focused space and
//! the address against the Essentials rules. The address is never logged here.

use tauri::{Manager, State, WebviewWindow};
use zephium_app::{Command, Handle};
use zephium_core::ids::ItemId;
use zephium_ipc::OperationAdmission;

/// Longest own name accepted at the edge, in bytes; an empty name clears it.
const MAX_ESSENTIAL_NAME_BYTES: usize = 512;
/// Longest start page address accepted at the edge, in bytes.
const MAX_ESSENTIAL_URL_BYTES: usize = 2048;

/// Parses an Essential id the same way tab groups parse theirs: bounded, and
/// only in its canonical form.
fn essential_id(value: &str) -> Option<ItemId> {
    if value.len() > super::MAX_ITEM_ID_BYTES {
        return None;
    }
    ItemId::parse(value).filter(|id| id.to_string() == value)
}

/// The shell command for one edit, or `None` when any part is malformed or
/// over its bound. Nothing is dispatched for a request that is not whole.
fn edit_command(id: &str, name: String, url: String) -> Option<Command> {
    if name.len() > MAX_ESSENTIAL_NAME_BYTES || url.len() > MAX_ESSENTIAL_URL_BYTES {
        return None;
    }
    Some(Command::EditEssential {
        id: essential_id(id)?,
        name,
        url,
    })
}

/// The shell command for one add, or `None` when the address is over its bound.
fn add_command(url: String) -> Option<Command> {
    if url.len() > MAX_ESSENTIAL_URL_BYTES {
        return None;
    }
    Some(Command::AddEssential { url })
}

#[tauri::command]
#[specta::specta]
pub(crate) fn essential_edit(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    id: String,
    name: String,
    url: String,
) -> OperationAdmission {
    if !super::authorize(&caller, super::CallerPolicy::Main, "essential_edit")
        || super::shutdown_started(caller.app_handle())
    {
        return super::rejected_operation();
    }
    let Some(command) = edit_command(&id, name, url) else {
        return super::rejected_operation();
    };
    super::dispatch_operation(caller.app_handle(), &shell, command)
}

#[tauri::command]
#[specta::specta]
pub(crate) fn essential_add(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    url: String,
) -> OperationAdmission {
    if !super::authorize(&caller, super::CallerPolicy::Main, "essential_add")
        || super::shutdown_started(caller.app_handle())
    {
        return super::rejected_operation();
    }
    let Some(command) = add_command(url) else {
        return super::rejected_operation();
    };
    super::dispatch_operation(caller.app_handle(), &shell, command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> String {
        ItemId::from(n).to_string()
    }

    #[test]
    fn a_whole_edit_or_add_becomes_one_command() {
        let edit = edit_command(&id(1), "Mail".into(), "https://example.com/".into());
        assert!(matches!(
            edit,
            Some(Command::EditEssential { id: got, name, url })
                if got == ItemId::from(1) && name == "Mail" && url == "https://example.com/"
        ));
        // An empty own name clears it; the address still goes through.
        assert!(matches!(
            edit_command(&id(2), String::new(), "https://example.com/".into()),
            Some(Command::EditEssential { name, .. }) if name.is_empty()
        ));
        assert!(matches!(
            add_command("https://example.com/".into()),
            Some(Command::AddEssential { url }) if url == "https://example.com/"
        ));
    }

    #[test]
    fn the_size_bounds_are_inclusive() {
        let address = "https://example.com/";
        assert!(
            edit_command(&id(1), "x".repeat(MAX_ESSENTIAL_NAME_BYTES), address.into()).is_some()
        );
        assert!(edit_command(&id(1), String::new(), "x".repeat(MAX_ESSENTIAL_URL_BYTES)).is_some());
        assert!(add_command("x".repeat(MAX_ESSENTIAL_URL_BYTES)).is_some());
    }

    #[test]
    fn a_malformed_or_oversized_edit_dispatches_nothing() {
        let address = "https://example.com/";
        let long_id = "x".repeat(crate::MAX_ITEM_ID_BYTES + 1);
        for id_text in ["not an id", "01arz3ndektsv4rrffq69g5fav", long_id.as_str()] {
            assert!(
                edit_command(id_text, "A".into(), address.into()).is_none(),
                "{id_text}"
            );
        }
        assert!(edit_command(
            &id(1),
            "x".repeat(MAX_ESSENTIAL_NAME_BYTES + 1),
            address.into()
        )
        .is_none());
        assert!(
            edit_command(&id(1), "A".into(), "x".repeat(MAX_ESSENTIAL_URL_BYTES + 1)).is_none()
        );
    }

    #[test]
    fn a_too_long_address_is_not_added() {
        assert!(add_command("x".repeat(MAX_ESSENTIAL_URL_BYTES + 1)).is_none());
    }
}
