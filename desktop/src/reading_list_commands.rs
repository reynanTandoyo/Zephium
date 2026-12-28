//! Fork (T-953): Tauri IPC command for `ReadingListCall`, and the call path the
//! Ask tools share with it (`assist_tools/saved.rs`).

use crate::{authorize, shutdown_started, CallerPolicy, Handle};
use tauri::{Manager, WebviewWindow};
use zephium_app::Command;
use zephium_core::ids::ProfileId;
use zephium_ipc::{ReadingListCall, ReadingListError, ReadingListResponse};

/// Reading list calls in flight at once, from the window and from Ask together.
static ADMISSION: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

#[tauri::command]
#[specta::specta]
pub(crate) async fn reading_list_call(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    call: zephium_ipc::ReadingListCall,
) -> zephium_ipc::ReadingListResponse {
    if !authorize(&caller, CallerPolicy::Main, "reading_list_call") {
        return ReadingListResponse::Error {
            error: ReadingListError::Unavailable,
        };
    }
    reading_list_request(&app, expected_profile, call).await
}

/// One reading list call with the checks every caller needs: the app is not
/// shutting down, the call is valid, the profile is well formed and the
/// admission limit has room. The window check stays with the command.
pub(crate) async fn reading_list_request(
    app: &tauri::AppHandle,
    expected_profile: String,
    call: ReadingListCall,
) -> ReadingListResponse {
    let failed = |error| ReadingListResponse::Error { error };
    if shutdown_started(app) {
        return failed(ReadingListError::Unavailable);
    }
    if !call.validate() {
        return failed(ReadingListError::Invalid);
    }
    let Some(expected_profile) =
        ProfileId::parse(&expected_profile).filter(|id| id.to_string() == expected_profile)
    else {
        return failed(ReadingListError::Invalid);
    };
    let shell = app.state::<Handle>().inner().clone();
    let Ok(permit) = ADMISSION.try_acquire() else {
        return failed(ReadingListError::Capacity);
    };
    let (send, receive) = tokio::sync::oneshot::channel();
    if !shell.dispatch(Command::ReadingListCall {
        expected_profile,
        call: Box::new(call),
        done: zephium_app::ReadingListCompletion::new(move |response| {
            let _permit = permit;
            let _ = send.send(response);
        }),
    }) {
        return failed(ReadingListError::Unavailable);
    }
    match tokio::time::timeout(std::time::Duration::from_secs(8), receive).await {
        Ok(Ok(response)) => response,
        _ => failed(ReadingListError::Unavailable),
    }
}
