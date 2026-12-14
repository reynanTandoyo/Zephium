//! Fork (T-953): Tauri IPC command for `ReadingListCall`.

use crate::{authorize, shutdown_started, CallerPolicy, Handle};
use tauri::{Manager, WebviewWindow};
use zephium_app::Command;
use zephium_core::ids::ProfileId;

#[tauri::command]
#[specta::specta]
pub(crate) async fn reading_list_call(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    expected_profile: String,
    call: zephium_ipc::ReadingListCall,
) -> zephium_ipc::ReadingListResponse {
    use zephium_ipc::{ReadingListError, ReadingListResponse};
    let failed = |error| ReadingListResponse::Error { error };
    if !authorize(&caller, CallerPolicy::Main, "reading_list_call") || shutdown_started(&app) {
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
    static ADMISSION: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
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
