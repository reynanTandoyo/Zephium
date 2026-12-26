//! Fork (T-1235): which switched-on optional block lists are not in use, so
//! Settings can say so instead of showing a switch that does nothing.

use super::*;

/// Settings keys of the switched-on lists that protect nothing right now.
#[tauri::command]
#[specta::specta]
pub(crate) fn blocker_unused_lists(caller: WebviewWindow) -> Vec<String> {
    if !authorize(&caller, CallerPolicy::Main, "blocker_unused_lists") {
        return Vec::new();
    }
    MANAGED_BLOCKER.get().map_or_else(Vec::new, |blocker| {
        blocker
            .unused_optional_lists()
            .into_iter()
            .map(str::to_owned)
            .collect()
    })
}
