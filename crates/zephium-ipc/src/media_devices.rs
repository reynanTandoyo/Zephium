//! Fork (T-787): the camera and microphone a site uses, as the site
//! settings chooser shows them.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Which device a chooser sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum MediaDeviceKindView {
    Camera,
    Microphone,
}

/// The devices the site's page in front can name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MediaDeviceListView {
    /// False until the site was allowed a camera or microphone in this
    /// page: the browser then names no device, so the lists are empty.
    pub labelled: bool,
    pub cameras: Vec<String>,
    pub microphones: Vec<String>,
    /// The camera Zephium picks when the person chose none.
    pub automatic_camera: Option<String>,
}

/// One site's chosen devices in the focused profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SiteMediaDevicesView {
    /// False where the system, not Zephium, asks which device to use.
    pub supported: bool,
    /// A private profile forgets its choices when it closes.
    pub private: bool,
    /// None picks the device automatically.
    pub camera: Option<String>,
    pub microphone: Option<String>,
    /// None when no page of the site is in front to name its devices.
    pub devices: Option<MediaDeviceListView>,
}
