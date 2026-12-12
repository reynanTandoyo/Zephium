//! Fork (T-787): the camera and microphone the person chose per site.
//!
//! Saved profiles keep their choices in the store and hand them to the
//! engine, which applies them in the site's pages; a private profile keeps
//! them in memory only, for as long as it lives. The site settings chooser
//! reads the choice with what the site's page in front can use, since only a
//! page the site may use the camera in can name its devices.

use zephium_core::media_devices::{
    DeviceLabel, MediaDeviceKind, MediaDeviceList, SiteMediaDevices, MAX_MEDIA_DEVICE_SITES,
};
use zephium_core::permissions::PageOrigin;
use zephium_ipc::{MediaDeviceListView, SiteMediaDevicesView};

use super::*;

/// Only WebView2 lets a site take any device without asking which; WebKit
/// asks through the system.
const ENGINE_CHOOSES_DEVICES: bool = cfg!(target_os = "windows");

fn list_view(list: MediaDeviceList) -> MediaDeviceListView {
    let label = |label: &DeviceLabel| label.as_str().to_owned();
    MediaDeviceListView {
        labelled: list.labelled,
        automatic_camera: list
            .automatic_camera
            .and_then(|index| list.cameras.get(index))
            .map(label),
        cameras: list.cameras.iter().map(label).collect(),
        microphones: list.microphones.iter().map(label).collect(),
    }
}

impl Shell {
    /// Reads a profile's choices once and hands them to the engine. A
    /// private profile starts with none.
    pub(super) fn ensure_media_device_sites(&mut self, profile: ProfileId) {
        if self.media_device_sites.contains_key(&profile) || self.profiles.get(profile).is_none() {
            return;
        }
        let sites = if self.media_devices_private(profile) {
            Vec::new()
        } else {
            let Some(sites) = self.store.media_device_sites(profile) else {
                return;
            };
            sites
        };
        self.engine.set_media_device_sites(profile, sites.clone());
        self.media_device_sites
            .insert(profile, sites.into_iter().collect());
    }

    fn media_devices_private(&self, profile: ProfileId) -> bool {
        self.profiles
            .get(profile)
            .is_none_or(|profile| profile.kind == ProfileKind::Incognito)
    }

    /// Chooses one device for `origin` in the focused profile, or with None
    /// goes back to the automatic choice.
    pub(super) fn set_site_media_device(
        &mut self,
        origin: PageOrigin,
        kind: MediaDeviceKind,
        label: Option<DeviceLabel>,
    ) -> bool {
        if !ENGINE_CHOOSES_DEVICES {
            return false;
        }
        let Some(profile) = self.windows.focused().map(|window| window.profile) else {
            return false;
        };
        self.ensure_media_device_sites(profile);
        let Some(current) = self.media_device_sites.get(&profile) else {
            return false;
        };
        let mut next = current.get(&origin).cloned().unwrap_or_default();
        next.set(kind, label);
        if current.get(&origin).cloned().unwrap_or_default() == next {
            return true;
        }
        if !next.is_empty()
            && !current.contains_key(&origin)
            && current.len() >= MAX_MEDIA_DEVICE_SITES
        {
            return false;
        }
        if !self.media_devices_private(profile)
            && !self
                .store
                .set_media_device_site(profile, origin.clone(), next.clone())
        {
            // The write may still land, so the next read asks the store
            // again rather than trust what was held.
            self.media_device_sites.remove(&profile);
            return false;
        }
        let Some(sites) = self.media_device_sites.get_mut(&profile) else {
            return false;
        };
        if next.is_empty() {
            sites.remove(&origin);
        } else {
            sites.insert(origin, next);
        }
        let sites = sites
            .iter()
            .map(|(origin, devices)| (origin.clone(), devices.clone()))
            .collect();
        self.engine.set_media_device_sites(profile, sites);
        true
    }

    /// The focused window's tab in front, when it shows a page of `origin`.
    fn media_device_page(&self, profile: ProfileId, origin: &PageOrigin) -> Option<ItemId> {
        let active = self.windows.focused()?.active?;
        if self.profile_of_item(active) != Some(profile) {
            return None;
        }
        let url = self.items.tab(active)?.url.as_ref()?;
        (PageOrigin::from_url(url).ok().as_ref() == Some(origin)).then_some(active)
    }

    pub(super) fn query_site_media_devices(
        &mut self,
        origin: PageOrigin,
        reply: std::sync::mpsc::SyncSender<Option<SiteMediaDevicesView>>,
    ) {
        let Some(profile) = self.windows.focused().map(|window| window.profile) else {
            let _ = reply.try_send(None);
            return;
        };
        self.ensure_media_device_sites(profile);
        let Some(sites) = self.media_device_sites.get(&profile) else {
            let _ = reply.try_send(None);
            return;
        };
        let chosen = sites.get(&origin).cloned().unwrap_or_default();
        let view = SiteMediaDevicesView {
            supported: ENGINE_CHOOSES_DEVICES,
            private: self.media_devices_private(profile),
            camera: chosen
                .camera
                .as_ref()
                .map(|label| label.as_str().to_owned()),
            microphone: chosen
                .microphone
                .as_ref()
                .map(|label| label.as_str().to_owned()),
            devices: None,
        };
        let page = ENGINE_CHOOSES_DEVICES
            .then(|| self.media_device_page(profile, &origin))
            .flatten();
        let Some(page) = page else {
            let _ = reply.try_send(Some(view));
            return;
        };
        self.engine.media_devices(
            page,
            origin,
            Box::new(move |list| {
                let _ = reply.try_send(Some(SiteMediaDevicesView {
                    devices: list.map(list_view),
                    ..view
                }));
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_listed_automatic_camera_is_named_by_its_label() {
        let view = list_view(MediaDeviceList {
            labelled: true,
            cameras: vec![
                DeviceLabel::parse("Windows Virtual Camera Device").unwrap(),
                DeviceLabel::parse("HP True Vision FHD Camera").unwrap(),
            ],
            microphones: vec![DeviceLabel::parse("Microphone Array").unwrap()],
            automatic_camera: Some(1),
        });
        assert_eq!(
            view.automatic_camera.as_deref(),
            Some("HP True Vision FHD Camera")
        );
        assert_eq!(view.cameras.len(), 2);
        assert_eq!(view.microphones, vec!["Microphone Array".to_owned()]);
        let unnamed = list_view(MediaDeviceList::default());
        assert!(!unnamed.labelled && unnamed.automatic_camera.is_none());
    }
}
