//! Fork (T-787): the camera and microphone a person chose for a site.
//!
//! A device is kept by its label as the page lists it ("HP True Vision FHD
//! Camera (04f2:b6bf)"). Unlike a device id, which the browser derives per
//! site and resets with the site's data, a label names the same device on
//! every site. Without a choice the engine picks the built-in camera first
//! (see zephium-engine `host/media_devices.js`) and leaves the microphone to
//! the system default.

use serde::Deserialize;

use crate::permissions::PageOrigin;

/// Sites a profile keeps a device choice for.
pub const MAX_MEDIA_DEVICE_SITES: usize = 512;
/// Characters of one device label.
pub const MAX_DEVICE_LABEL_CHARS: usize = 128;
/// Devices of one kind a page list may name.
pub const MAX_LISTED_DEVICES: usize = 16;
/// Bytes of a page's device list answer.
pub const MAX_DEVICE_LIST_BYTES: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaDeviceKind {
    Camera,
    Microphone,
}

/// One device's label: 1 to 128 characters, no control characters, no
/// leading or trailing space.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceLabel(Box<str>);

impl DeviceLabel {
    pub fn parse(value: &str) -> Option<Self> {
        let count = value.chars().count();
        (count > 0
            && count <= MAX_DEVICE_LABEL_CHARS
            && value.trim() == value
            && !value.chars().any(char::is_control))
        .then(|| Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The devices a person chose for one site; None is the automatic choice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteMediaDevices {
    pub camera: Option<DeviceLabel>,
    pub microphone: Option<DeviceLabel>,
}

impl SiteMediaDevices {
    pub fn is_empty(&self) -> bool {
        self.camera.is_none() && self.microphone.is_none()
    }

    pub fn get(&self, kind: MediaDeviceKind) -> Option<&DeviceLabel> {
        match kind {
            MediaDeviceKind::Camera => self.camera.as_ref(),
            MediaDeviceKind::Microphone => self.microphone.as_ref(),
        }
    }

    pub fn set(&mut self, kind: MediaDeviceKind, label: Option<DeviceLabel>) {
        match kind {
            MediaDeviceKind::Camera => self.camera = label,
            MediaDeviceKind::Microphone => self.microphone = label,
        }
    }
}

/// Every site of one profile with a device choice.
pub type MediaDeviceSites = Vec<(PageOrigin, SiteMediaDevices)>;

/// What an open page of the site can use right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaDeviceList {
    /// False until the site may use the camera or microphone: the browser
    /// names no device before that, so there is nothing to choose from.
    pub labelled: bool,
    pub cameras: Vec<DeviceLabel>,
    pub microphones: Vec<DeviceLabel>,
    /// The camera the site gets without a choice, as an index of `cameras`.
    pub automatic_camera: Option<usize>,
}

/// The engine's answer to "which devices can the site use", or None.
pub type MediaDevicesDone = Box<dyn FnOnce(Option<MediaDeviceList>) + Send>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawList {
    l: u8,
    c: Vec<String>,
    m: Vec<String>,
    d: i64,
}

/// Reads a page's device list `{"l":0|1,"c":[..],"m":[..],"d":index|-1}`.
/// The page world wrote it, so it is bounded and checked: an oversized
/// answer, an unknown field, too many devices or an index outside the
/// cameras is refused whole; labels that are not valid are dropped, and so
/// are repeats.
pub fn parse_device_list(answer: &str) -> Option<MediaDeviceList> {
    if answer.len() > MAX_DEVICE_LIST_BYTES {
        return None;
    }
    let raw: RawList = serde_json::from_str(answer).ok()?;
    if raw.l > 1 || raw.c.len() > MAX_LISTED_DEVICES || raw.m.len() > MAX_LISTED_DEVICES {
        return None;
    }
    let labels = |values: &[String]| {
        let mut out: Vec<DeviceLabel> = Vec::new();
        for value in values {
            if let Some(label) = DeviceLabel::parse(value) {
                if !out.contains(&label) {
                    out.push(label);
                }
            }
        }
        out
    };
    let automatic = match raw.d {
        -1 => None,
        index if index >= 0 && (index as usize) < raw.c.len() => {
            DeviceLabel::parse(&raw.c[index as usize])
        }
        _ => return None,
    };
    let cameras = labels(&raw.c);
    let microphones = labels(&raw.m);
    let labelled = raw.l == 1;
    if !labelled && (!cameras.is_empty() || !microphones.is_empty()) {
        // Unnamed devices have no label to list.
        return None;
    }
    let automatic_camera =
        automatic.and_then(|label| cameras.iter().position(|camera| *camera == label));
    Some(MediaDeviceList {
        labelled,
        cameras,
        microphones,
        automatic_camera,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_bounded_and_printable() {
        assert!(DeviceLabel::parse("HP True Vision FHD Camera (04f2:b6bf)").is_some());
        assert!(DeviceLabel::parse(&"é".repeat(MAX_DEVICE_LABEL_CHARS)).is_some());
        for refused in [
            String::new(),
            " Camera".into(),
            "Camera ".into(),
            "Cam\nera".into(),
            "Cam\u{0}era".into(),
            "x".repeat(MAX_DEVICE_LABEL_CHARS + 1),
        ] {
            assert!(DeviceLabel::parse(&refused).is_none(), "{refused:?}");
        }
    }

    #[test]
    fn a_site_choice_is_set_per_kind() {
        let mut devices = SiteMediaDevices::default();
        assert!(devices.is_empty());
        devices.set(MediaDeviceKind::Camera, DeviceLabel::parse("Front"));
        assert_eq!(
            devices
                .get(MediaDeviceKind::Camera)
                .map(DeviceLabel::as_str),
            Some("Front")
        );
        assert!(devices.get(MediaDeviceKind::Microphone).is_none());
        devices.set(MediaDeviceKind::Camera, None);
        assert!(devices.is_empty());
    }

    #[test]
    fn a_page_list_is_read_with_its_automatic_camera() {
        let list = parse_device_list(
            r#"{"l":1,"c":["Windows Virtual Camera Device","HP True Vision FHD Camera (04f2:b6bf)"],"m":["Microphone Array (Realtek(R) Audio)"],"d":1}"#,
        )
        .unwrap();
        assert!(list.labelled);
        assert_eq!(list.cameras.len(), 2);
        assert_eq!(list.microphones.len(), 1);
        assert_eq!(list.automatic_camera, Some(1));
        // Before the site may use a device there is nothing to name.
        assert_eq!(
            parse_device_list(r#"{"l":0,"c":[],"m":[],"d":-1}"#),
            Some(MediaDeviceList::default())
        );
    }

    #[test]
    fn invalid_labels_and_repeats_are_dropped() {
        let list = parse_device_list(r#"{"l":1,"c":["A","A"," B","","C\n"],"m":["M","M"],"d":-1}"#)
            .unwrap();
        assert_eq!(list.cameras, vec![DeviceLabel::parse("A").unwrap()]);
        assert_eq!(list.microphones, vec![DeviceLabel::parse("M").unwrap()]);
        assert_eq!(list.automatic_camera, None);
        // The automatic camera follows its label, even after a repeat.
        let list = parse_device_list(r#"{"l":1,"c":["A","A","B"],"m":[],"d":2}"#).unwrap();
        assert_eq!(list.automatic_camera, Some(1));
    }

    #[test]
    fn a_malformed_or_oversized_list_is_refused_whole() {
        let many = format!(
            r#"{{"l":1,"c":[{}],"m":[],"d":-1}}"#,
            vec!["\"x\""; MAX_LISTED_DEVICES + 1].join(",")
        );
        let huge = format!(
            r#"{{"l":1,"c":["{}"],"m":[],"d":-1}}"#,
            "x".repeat(MAX_DEVICE_LIST_BYTES)
        );
        for refused in [
            "",
            "null",
            "[]",
            r#"{"l":1,"c":[],"m":[]}"#,
            r#"{"l":2,"c":[],"m":[],"d":-1}"#,
            r#"{"l":1,"c":["A"],"m":[],"d":1}"#,
            r#"{"l":1,"c":["A"],"m":[],"d":-2}"#,
            r#"{"l":1,"c":["A"],"m":[],"d":0,"x":1}"#,
            r#"{"l":0,"c":["A"],"m":[],"d":-1}"#,
            r#"{"l":1,"c":[1],"m":[],"d":-1}"#,
            many.as_str(),
            huge.as_str(),
        ] {
            assert_eq!(parse_device_list(refused), None, "{refused}");
        }
    }
}
