//! Fork (T-787): the camera and microphone a person chose per site, in the
//! fork database (`site_media_devices`, `FORK_META` v12), keyed by profile
//! and the site's canonical origin. Private profiles never reach the store.

use super::*;

use zephium_core::media_devices::{
    DeviceLabel, MediaDeviceSites, SiteMediaDevices, MAX_MEDIA_DEVICE_SITES,
};
use zephium_core::permissions::PageOrigin;

impl Hub {
    fn media_device_sites_available(&self, profile: ProfileId) -> bool {
        self.registry.contains(&profile) && self.recovery_required.is_none()
    }

    pub(crate) fn media_device_sites(&mut self, profile: ProfileId) -> Option<MediaDeviceSites> {
        if !self.media_device_sites_available(profile) {
            return None;
        }
        let owner = profile.to_string();
        let rows = self.with_assist_meta(|conn| -> rusqlite::Result<Vec<_>> {
            conn.prepare_cached(
                "SELECT origin, camera, microphone FROM site_media_devices
                 WHERE profile_id = ?1 ORDER BY origin LIMIT ?2",
            )?
            .query_map(
                rusqlite::params![owner, MAX_MEDIA_DEVICE_SITES as i64],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )?
            .collect()
        })?;
        match rows {
            // A row that is not a canonical origin, or a label that is not
            // valid, is never trusted as one.
            Ok(rows) => Some(
                rows.into_iter()
                    .filter_map(|(origin, camera, microphone)| {
                        let devices = SiteMediaDevices {
                            camera: camera.as_deref().and_then(DeviceLabel::parse),
                            microphone: microphone.as_deref().and_then(DeviceLabel::parse),
                        };
                        let origin = PageOrigin::parse_exact(&origin).ok()?;
                        (!devices.is_empty()).then_some((origin, devices))
                    })
                    .collect(),
            ),
            Err(e) => {
                eprintln!("store: media_device_sites failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Keeps one site's choice, or removes it when both are automatic. A new
    /// site past `MAX_MEDIA_DEVICE_SITES` is refused.
    pub(crate) fn set_media_device_site(
        &mut self,
        profile: ProfileId,
        origin: &PageOrigin,
        devices: &SiteMediaDevices,
    ) -> bool {
        if !self.media_device_sites_available(profile) {
            return false;
        }
        let owner = profile.to_string();
        let camera = devices.camera.as_ref().map(DeviceLabel::as_str);
        let microphone = devices.microphone.as_ref().map(DeviceLabel::as_str);
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<bool> {
            if camera.is_none() && microphone.is_none() {
                conn.prepare_cached(
                    "DELETE FROM site_media_devices WHERE profile_id = ?1 AND origin = ?2",
                )?
                .execute(rusqlite::params![owner, origin.as_str()])?;
                return Ok(true);
            }
            let tx = conn.unchecked_transaction()?;
            let (count, present) = tx
                .prepare_cached(
                    "SELECT count(*), EXISTS(SELECT 1 FROM site_media_devices
                         WHERE profile_id = ?1 AND origin = ?2)
                     FROM site_media_devices WHERE profile_id = ?1",
                )?
                .query_row(rusqlite::params![owner, origin.as_str()], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?))
                })?;
            if !present && count >= MAX_MEDIA_DEVICE_SITES as i64 {
                return Ok(false);
            }
            tx.prepare_cached(
                "INSERT INTO site_media_devices(profile_id, origin, camera, microphone)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(profile_id, origin)
                 DO UPDATE SET camera = excluded.camera, microphone = excluded.microphone",
            )?
            .execute(rusqlite::params![
                owner,
                origin.as_str(),
                camera,
                microphone
            ])?;
            tx.commit()?;
            Ok(true)
        });
        match result {
            Some(Ok(written)) => written,
            Some(Err(e)) => {
                eprintln!("store: set_media_device_site failed for profile {profile}: {e}");
                false
            }
            None => false,
        }
    }

    /// Removes every device choice of a deleted profile. Best effort and
    /// idempotent: the deletion journal repeats it.
    pub(super) fn purge_profile_media_devices(&mut self, profile: ProfileId) {
        let owner = profile.to_string();
        let purged = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM site_media_devices WHERE profile_id = ?1")?
                .execute([owner])
        });
        if !matches!(purged, Some(Ok(_))) {
            eprintln!("store: purging device choices failed for deleted profile {profile}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered_hub() -> (Hub, ProfileId) {
        let mut hub = Hub::in_memory().unwrap();
        let profile = ProfileId::from(1);
        hub.registry.insert(profile);
        (hub, profile)
    }

    fn origin(value: &str) -> PageOrigin {
        PageOrigin::parse_exact(value).unwrap()
    }

    fn devices(camera: Option<&str>, microphone: Option<&str>) -> SiteMediaDevices {
        SiteMediaDevices {
            camera: camera.and_then(DeviceLabel::parse),
            microphone: microphone.and_then(DeviceLabel::parse),
        }
    }

    #[test]
    fn a_choice_is_kept_per_site_and_profile_and_forgotten_when_automatic() {
        let (mut hub, profile) = registered_hub();
        let other = ProfileId::from(2);
        hub.registry.insert(other);
        assert_eq!(hub.media_device_sites(profile), Some(Vec::new()));
        let teams = origin("https://teams.microsoft.com");
        let chosen = devices(Some("HP True Vision FHD Camera (04f2:b6bf)"), None);
        assert!(hub.set_media_device_site(profile, &teams, &chosen));
        assert_eq!(
            hub.media_device_sites(profile),
            Some(vec![(teams.clone(), chosen)])
        );
        // Another profile sees none of it.
        assert_eq!(hub.media_device_sites(other), Some(Vec::new()));

        let both = devices(Some("Front"), Some("Microphone Array"));
        assert!(hub.set_media_device_site(profile, &teams, &both));
        assert_eq!(
            hub.media_device_sites(profile),
            Some(vec![(teams.clone(), both)])
        );
        assert!(hub.set_media_device_site(profile, &teams, &SiteMediaDevices::default()));
        assert_eq!(hub.media_device_sites(profile), Some(Vec::new()));
    }

    #[test]
    fn the_list_is_bounded_and_an_unknown_profile_has_none() {
        let (mut hub, profile) = registered_hub();
        let chosen = devices(Some("Front"), None);
        for index in 0..MAX_MEDIA_DEVICE_SITES {
            assert!(hub.set_media_device_site(
                profile,
                &origin(&format!("https://site{index}.example")),
                &chosen
            ));
        }
        assert!(!hub.set_media_device_site(profile, &origin("https://one-more.example"), &chosen));
        // A site already kept may still change.
        assert!(hub.set_media_device_site(
            profile,
            &origin("https://site0.example"),
            &devices(None, Some("Headset"))
        ));
        assert_eq!(
            hub.media_device_sites(profile).unwrap().len(),
            MAX_MEDIA_DEVICE_SITES
        );
        let stranger = ProfileId::from(9);
        assert_eq!(hub.media_device_sites(stranger), None);
        assert!(!hub.set_media_device_site(stranger, &origin("https://a.example"), &chosen));
    }

    #[test]
    fn a_deleted_profile_loses_its_choices_only() {
        let (mut hub, profile) = registered_hub();
        let other = ProfileId::from(2);
        hub.registry.insert(other);
        let chosen = devices(Some("Front"), None);
        assert!(hub.set_media_device_site(profile, &origin("https://a.example"), &chosen));
        assert!(hub.set_media_device_site(other, &origin("https://a.example"), &chosen));
        hub.purge_profile_media_devices(profile);
        assert_eq!(hub.media_device_sites(profile), Some(Vec::new()));
        assert_eq!(hub.media_device_sites(other).unwrap().len(), 1);
    }

    #[test]
    fn the_schema_refuses_rows_that_are_not_a_choice() {
        let (mut hub, _) = registered_hub();
        let refused = hub
            .with_assist_meta(|conn| {
                [
                    "INSERT INTO site_media_devices VALUES ('1', 'https://a.example', NULL, NULL)",
                    "INSERT INTO site_media_devices VALUES ('1', '', 'Cam', NULL)",
                    "INSERT INTO site_media_devices VALUES ('', 'https://a.example', 'Cam', NULL)",
                    "INSERT INTO site_media_devices VALUES ('1', 'https://a.example', '', NULL)",
                ]
                .iter()
                .all(|sql| conn.execute(sql, []).is_err())
                    && conn
                        .execute(
                            "INSERT INTO site_media_devices VALUES ('1', 'https://a.example', ?1, NULL)",
                            ["x".repeat(513)],
                        )
                        .is_err()
            })
            .unwrap();
        assert!(refused);
    }

    #[test]
    fn a_tampered_row_is_not_trusted() {
        let (mut hub, profile) = registered_hub();
        let owner = profile.to_string();
        hub.with_assist_meta(|conn| {
            conn.execute(
                "INSERT INTO site_media_devices VALUES (?1, 'https://a.example/path', 'Cam', NULL)",
                [&owner],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO site_media_devices VALUES (?1, 'https://b.example', ' Cam', NULL)",
                [&owner],
            )
            .unwrap();
        })
        .unwrap();
        assert_eq!(hub.media_device_sites(profile), Some(Vec::new()));
    }
}
