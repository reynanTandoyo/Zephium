//! Fork (T-787): the site settings camera and microphone chooser. Chrome
//! names the site; the actor picks the focused profile.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Manager, State, WebviewWindow};
use zephium_app::Handle;
use zephium_core::media_devices::{MediaDeviceKind, MAX_DEVICE_LABEL_CHARS};
use zephium_core::permissions::PageOrigin;
use zephium_ipc::{MediaDeviceKindView, SiteMediaDevicesView};

use super::{authorize, shutdown_started, AtomicFlagReset, CallerPolicy};

static SITE_MEDIA_DEVICES_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static SITE_MEDIA_DEVICE_SET_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// How long chrome waits for the actor, and the page asked through it.
const ANSWER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

fn device_kind(kind: MediaDeviceKindView) -> MediaDeviceKind {
    match kind {
        MediaDeviceKindView::Camera => MediaDeviceKind::Camera,
        MediaDeviceKindView::Microphone => MediaDeviceKind::Microphone,
    }
}

/// One site's chosen camera and microphone in the focused profile, with the
/// devices its page in front can name.
#[tauri::command]
#[specta::specta]
pub(crate) async fn site_media_devices(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    origin: String,
) -> Result<SiteMediaDevicesView, ()> {
    if !authorize(&caller, CallerPolicy::Main, "site_media_devices") {
        return Err(());
    }
    let origin = PageOrigin::parse_exact(&origin).map_err(|_| ())?;
    if SITE_MEDIA_DEVICES_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(());
    }
    let _guard = AtomicFlagReset(&SITE_MEDIA_DEVICES_IN_FLIGHT);
    let request = shell.site_media_devices(origin);
    tauri::async_runtime::spawn_blocking(move || {
        request.recv_timeout(ANSWER_TIMEOUT).ok().flatten()
    })
    .await
    .ok()
    .flatten()
    .ok_or(())
}

/// Chooses the camera or microphone a site of the focused profile uses; no
/// label goes back to the automatic choice. True once the choice is kept.
#[tauri::command]
#[specta::specta]
pub(crate) async fn site_media_device_set(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    origin: String,
    kind: MediaDeviceKindView,
    label: Option<String>,
) -> Result<bool, ()> {
    if !authorize(&caller, CallerPolicy::Main, "site_media_device_set")
        || shutdown_started(caller.app_handle())
    {
        return Err(());
    }
    // A label is at most 128 characters of at most 4 bytes; the actor
    // checks the rest.
    if label
        .as_ref()
        .is_some_and(|label| label.len() > MAX_DEVICE_LABEL_CHARS * 4)
    {
        return Err(());
    }
    let origin = PageOrigin::parse_exact(&origin).map_err(|_| ())?;
    if SITE_MEDIA_DEVICE_SET_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Err(());
    }
    let _guard = AtomicFlagReset(&SITE_MEDIA_DEVICE_SET_IN_FLIGHT);
    let request = shell.set_site_media_device(origin, device_kind(kind), label.as_deref());
    tauri::async_runtime::spawn_blocking(move || {
        request.recv_timeout(ANSWER_TIMEOUT).unwrap_or(false)
    })
    .await
    .map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_chooser_kind_maps_to_its_device() {
        assert_eq!(
            device_kind(MediaDeviceKindView::Camera),
            MediaDeviceKind::Camera
        );
        assert_eq!(
            device_kind(MediaDeviceKindView::Microphone),
            MediaDeviceKind::Microphone
        );
    }
}
