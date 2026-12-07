//! Fork-owned (T-591, `docs/fork-ask-zephium.md` D12): the desktop's one Python
//! sandbox for Ask Zephium. It owns the sandbox root, tells Settings whether
//! Python was found, removes a chat's scratch folder when the chat is deleted
//! and sweeps leftovers of deleted chats at startup. Nothing here starts a
//! script; the `run_sandbox_script` tool does that, and only when the setting
//! `assist.sandbox_python` is on.
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;
use zephium_sandbox::{Sandbox, Status};

use crate::{authorize, CallerPolicy};

/// Folder name of the sandbox inside the profile data folder.
const ROOT_NAME: &str = "ask-sandbox";

static SANDBOX: OnceLock<Arc<Sandbox>> = OnceLock::new();

/// The desktop's sandbox, once [`install`] has run.
pub(crate) fn sandbox() -> Option<Arc<Sandbox>> {
    SANDBOX.get().cloned()
}

/// What Settings shows next to the sandbox switch.
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, specta::Type)]
#[serde(deny_unknown_fields)]
pub(crate) struct AssistSandboxStatusV1 {
    /// Exactly `available`, `python_missing` or `unsupported`.
    pub(crate) state: String,
    /// The Python version (for example `3.13`) when `state` is `available`.
    pub(crate) version: Option<String>,
}

/// The one place a sandbox status becomes its closed wire form.
fn state_of(status: &Status) -> AssistSandboxStatusV1 {
    let (state, version) = match status {
        Status::Available { version } => ("available", Some(version.clone())),
        Status::PythonNotFound => ("python_missing", None),
        Status::Unavailable => ("unsupported", None),
    };
    AssistSandboxStatusV1 {
        state: state.to_owned(),
        version,
    }
}

fn unsupported() -> AssistSandboxStatusV1 {
    state_of(&Status::Unavailable)
}

/// Whether Python is available for the sandbox. It reveals nothing but that;
/// Python is found by reading records and is never run.
#[tauri::command]
#[specta::specta]
pub(crate) async fn assist_sandbox_status(caller: WebviewWindow) -> AssistSandboxStatusV1 {
    if !authorize(&caller, CallerPolicy::Main, "assist_sandbox_status") {
        return unsupported();
    }
    let Some(sandbox) = sandbox() else {
        return unsupported();
    };
    tauri::async_runtime::spawn_blocking(move || state_of(&sandbox.status()))
        .await
        .unwrap_or_else(|_| unsupported())
}

/// Forgets the scratch folder of a deleted chat.
#[cfg(feature = "work-product")]
fn forget_chat(id: &str) {
    if let Some(sandbox) = sandbox() {
        let _ = sandbox.forget_session(id);
    }
}

/// Removes the folders of chats that no longer exist. Does nothing when the
/// list of existing chats cannot be read: an unknown list must never delete a
/// chat's files. Returns how many folders were removed.
fn sweep_with(sandbox: &Sandbox, ids: impl FnOnce() -> Option<Vec<String>>) -> Option<usize> {
    let keep = ids()?;
    Some(sandbox.sweep_orphans(&keep))
}

/// Creates the sandbox under the profile data folder, registers the deletion
/// hook and starts the startup sweep.
#[cfg(feature = "work-product")]
pub(crate) fn install(data_dir: &std::path::Path, store: Arc<zephium_store::SqliteStore>) {
    let sandbox = Arc::new(Sandbox::new(data_dir.join(ROOT_NAME)));
    if SANDBOX.set(sandbox.clone()).is_err() {
        return;
    }
    crate::assist_store::set_delete_hook(forget_chat);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = sweep_with(&sandbox, || {
            store
                .with_assist_meta(|conn| zephium_store::assist_sessions::all_ids(conn).ok())
                .flatten()
        });
    });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;

    use super::*;

    fn test_sandbox() -> (tempfile::TempDir, Sandbox) {
        let dir = tempfile::tempdir().unwrap();
        let sandbox = Sandbox::new(dir.path().join(ROOT_NAME));
        (dir, sandbox)
    }

    fn make_session(dir: &tempfile::TempDir, id: &str) -> std::path::PathBuf {
        let work = dir
            .path()
            .join(ROOT_NAME)
            .join("sessions")
            .join(id)
            .join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("a.txt"), b"x").unwrap();
        work
    }

    #[test]
    fn the_three_statuses_map_to_the_three_strings_and_the_version() {
        let available = state_of(&Status::Available {
            version: "3.13".into(),
        });
        assert_eq!(available.state, "available");
        assert_eq!(available.version.as_deref(), Some("3.13"));
        let missing = state_of(&Status::PythonNotFound);
        assert_eq!(
            (missing.state.as_str(), missing.version),
            ("python_missing", None)
        );
        let unsupported = state_of(&Status::Unavailable);
        assert_eq!(
            (unsupported.state.as_str(), unsupported.version),
            ("unsupported", None)
        );
    }

    #[test]
    fn forgetting_a_chat_removes_its_folder_and_only_its_folder() {
        let (dir, sandbox) = test_sandbox();
        let gone = make_session(&dir, "gone-1");
        let other = make_session(&dir, "other-1");
        assert!(sandbox.forget_session("gone-1"));
        assert!(!gone.exists());
        assert!(other.exists());
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn the_delete_hook_forgets_the_folder_of_the_deleted_chat() {
        let dir = tempfile::tempdir().unwrap().keep();
        let sandbox = Arc::new(Sandbox::new(dir.join(ROOT_NAME)));
        assert!(
            SANDBOX.set(sandbox).is_ok(),
            "only this test sets the global"
        );
        let session = |id: &str| dir.join(ROOT_NAME).join("sessions").join(id).join("work");
        for id in ["hook-gone", "hook-kept"] {
            fs::create_dir_all(session(id)).unwrap();
        }
        forget_chat("hook-gone");
        assert!(!session("hook-gone").exists());
        assert!(session("hook-kept").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_sweep_keeps_known_chats_and_removes_the_rest() {
        let (dir, sandbox) = test_sandbox();
        let kept = make_session(&dir, "kept-1");
        let orphan = make_session(&dir, "orphan-1");
        let removed = sweep_with(&sandbox, || Some(vec!["kept-1".to_owned()]));
        assert_eq!(removed, Some(1));
        assert!(kept.exists());
        assert!(!orphan.exists());
    }

    #[test]
    fn the_sweep_does_not_run_when_the_chat_list_is_unreadable() {
        let (dir, sandbox) = test_sandbox();
        let orphan = make_session(&dir, "orphan-2");
        let asked = Cell::new(false);
        let removed = sweep_with(&sandbox, || {
            asked.set(true);
            None
        });
        assert!(asked.get());
        assert_eq!(removed, None);
        assert!(orphan.exists(), "an unknown chat list deletes nothing");
    }
}
