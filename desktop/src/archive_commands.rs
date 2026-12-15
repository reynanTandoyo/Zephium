//! Fork (T-954): Tauri IPC command for `ArchiveCall` (searchable archived tabs).

use crate::{authorize, shutdown_started, CallerPolicy, Handle};
use tauri::{Manager, WebviewWindow};
use zephium_app::Command;
use zephium_core::ids::ProfileId;

#[tauri::command]
#[specta::specta]
pub(crate) async fn archive_call(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    call: zephium_ipc::ArchiveCall,
) -> zephium_ipc::ArchiveResponse {
    use zephium_ipc::{ArchiveError, ArchiveResponse};
    let failed = |error| ArchiveResponse::Error { error };
    if !authorize(&caller, CallerPolicy::Main, "archive_call") || shutdown_started(&app) {
        return failed(ArchiveError::Unavailable);
    }
    if !call.validate() {
        return failed(ArchiveError::Invalid);
    }
    let Some(expected_profile) =
        ProfileId::parse(&expected_profile).filter(|id| id.to_string() == expected_profile)
    else {
        return failed(ArchiveError::Invalid);
    };
    let shell = app.state::<Handle>().inner().clone();
    static ADMISSION: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let Ok(permit) = ADMISSION.try_acquire() else {
        return failed(ArchiveError::Capacity);
    };
    let (send, receive) = tokio::sync::oneshot::channel();
    if !shell.dispatch(Command::ArchiveCall {
        expected_profile,
        call: Box::new(call),
        done: zephium_app::ArchiveCompletion::new(move |response| {
            let _permit = permit;
            let _ = send.send(response);
        }),
    }) {
        return failed(ArchiveError::Unavailable);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(8), receive).await {
        Ok(Ok(response)) => response,
        _ => failed(ArchiveError::Unavailable),
    }
}
