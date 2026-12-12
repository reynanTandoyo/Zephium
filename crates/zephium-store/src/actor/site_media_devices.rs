//! Fork (T-787): the device choices per site as seen from outside the actor
//! thread. They run as fork database jobs, like the saved-conversation
//! labels, so the upstream command list stays as it is.

use super::{Cmd, SqliteStore};
use zephium_core::ids::ProfileId;
use zephium_core::media_devices::{MediaDeviceSites, SiteMediaDevices};
use zephium_core::permissions::PageOrigin;

impl SqliteStore {
    pub(super) fn ask_media_device_sites(&self, profile: ProfileId) -> Option<MediaDeviceSites> {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.media_device_sites(profile));
            }))
        })
        .flatten()
    }

    pub(super) fn ask_set_media_device_site(
        &self,
        profile: ProfileId,
        origin: PageOrigin,
        devices: SiteMediaDevices,
    ) -> bool {
        self.ask(|reply| {
            Cmd::AssistMeta(Box::new(move |hub| {
                let _ = reply.send(hub.set_media_device_site(profile, &origin, &devices));
            }))
        })
        .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::media_devices::DeviceLabel;
    use zephium_core::ports::store::Store;

    #[test]
    fn an_unknown_profile_has_no_choices_and_cannot_keep_one() {
        let store = SqliteStore::in_memory().unwrap();
        let stranger = ProfileId::from(77);
        assert_eq!(store.media_device_sites(stranger), None);
        let devices = SiteMediaDevices {
            camera: DeviceLabel::parse("Front"),
            microphone: None,
        };
        let origin = PageOrigin::parse_exact("https://teams.microsoft.com").unwrap();
        assert!(!store.set_media_device_site(stranger, origin, devices));
    }
}
