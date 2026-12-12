//! Fork (T-787): the camera and microphone each site uses.

use super::*;

use zephium_core::media_devices::{DeviceLabel, MediaDeviceKind};
#[cfg(target_os = "windows")]
use zephium_core::media_devices::{MediaDeviceList, SiteMediaDevices, MAX_MEDIA_DEVICE_SITES};
use zephium_core::permissions::PageOrigin;
use zephium_ipc::SiteMediaDevicesView;

fn origin(value: &str) -> PageOrigin {
    PageOrigin::parse_exact(value).unwrap()
}

fn label(value: &str) -> Option<DeviceLabel> {
    Some(DeviceLabel::parse(value).unwrap())
}

fn ready(store: Arc<FakeStore>) -> (Shell, Arc<FakeEngine>, Screen) {
    let (mut shell, engine, screen) = setup_with(store);
    shell.handle(Command::Bootstrap);
    shell.handle(Command::SetWindowFocused(true));
    (shell, engine, screen)
}

#[cfg(target_os = "windows")]
fn make_private(shell: &mut Shell) -> ProfileId {
    let profile = shell.windows.focused().unwrap().profile;
    let mut private = shell.profiles.remove(profile).unwrap();
    private.kind = ProfileKind::Incognito;
    assert!(shell.profiles.insert(private));
    profile
}

fn query(shell: &mut Shell, site: &str) -> SiteMediaDevicesView {
    let (reply, receiver) = std::sync::mpsc::sync_channel(1);
    shell.handle(Command::SiteMediaDevices {
        origin: origin(site),
        reply,
    });
    receiver.try_recv().unwrap().unwrap()
}

fn choose(
    shell: &mut Shell,
    site: &str,
    kind: MediaDeviceKind,
    device: Option<DeviceLabel>,
) -> bool {
    let (reply, receiver) = std::sync::mpsc::sync_channel(1);
    shell.handle(Command::SetSiteMediaDevice {
        origin: origin(site),
        kind,
        label: device,
        reply,
    });
    receiver.try_recv().unwrap()
}

#[cfg(target_os = "windows")]
fn pushed(engine: &FakeEngine) -> Vec<(ProfileId, Vec<(PageOrigin, SiteMediaDevices)>)> {
    engine.media_device_sites.lock().unwrap().clone()
}

#[cfg(target_os = "windows")]
#[test]
fn a_choice_is_kept_per_site_and_handed_to_the_engine() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, _screen) = ready(store.clone());
    let profile = shell.windows.focused().unwrap().profile;
    let view = query(&mut shell, "https://meet.example");
    assert!(view.supported && !view.private);
    assert_eq!((view.camera, view.microphone), (None, None));
    assert!(choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Camera,
        label("USB Camera (046d:0825)"),
    ));
    assert!(choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Microphone,
        label("Headset Microphone"),
    ));
    let saved = store.media_device_sites.lock().unwrap()[&profile].clone();
    assert_eq!(
        saved,
        vec![(
            origin("https://meet.example"),
            SiteMediaDevices {
                camera: label("USB Camera (046d:0825)"),
                microphone: label("Headset Microphone"),
            },
        )]
    );
    assert_eq!(pushed(&engine).last().unwrap(), &(profile, saved));
    let view = query(&mut shell, "https://meet.example");
    assert_eq!(view.camera.as_deref(), Some("USB Camera (046d:0825)"));
    assert_eq!(view.microphone.as_deref(), Some("Headset Microphone"));
    // Another site keeps the automatic choice.
    let other = query(&mut shell, "https://other.example");
    assert_eq!((other.camera, other.microphone), (None, None));

    // Automatic for both forgets the site.
    assert!(choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Camera,
        None,
    ));
    assert!(choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Microphone,
        None,
    ));
    assert!(store.media_device_sites.lock().unwrap()[&profile].is_empty());
    assert_eq!(pushed(&engine).last().unwrap(), &(profile, Vec::new()));
}

#[cfg(target_os = "windows")]
#[test]
fn saved_choices_are_read_once_and_reach_the_engine_at_start() {
    let store = Arc::new(FakeStore::default());
    let (shell, engine, _screen) = ready(store.clone());
    let profile = shell.windows.focused().unwrap().profile;
    let reads = store
        .site_list_reads
        .lock()
        .unwrap()
        .iter()
        .filter(|(list, owner)| *list == "media_device_sites" && *owner == profile)
        .count();
    assert_eq!(reads, 1);
    assert!(pushed(&engine).iter().any(|(owner, _)| *owner == profile));
}

#[cfg(target_os = "windows")]
#[test]
fn a_private_profile_keeps_its_choice_in_memory_only() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, _screen) = ready(store.clone());
    let profile = make_private(&mut shell);
    shell.media_device_sites.remove(&profile);
    assert!(choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Camera,
        label("Front Camera"),
    ));
    assert!(store.media_device_sites.lock().unwrap().is_empty());
    let view = query(&mut shell, "https://meet.example");
    assert!(view.private);
    assert_eq!(view.camera.as_deref(), Some("Front Camera"));
    assert_eq!(
        pushed(&engine).last().unwrap().1,
        vec![(
            origin("https://meet.example"),
            SiteMediaDevices {
                camera: label("Front Camera"),
                microphone: None,
            },
        )]
    );
}

#[cfg(target_os = "windows")]
#[test]
fn a_refused_write_is_not_applied_and_is_read_again() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, _screen) = ready(store.clone());
    let before = pushed(&engine).len();
    store
        .media_device_writes_fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(!choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Camera,
        label("Front Camera"),
    ));
    assert_eq!(pushed(&engine).len(), before);
    store
        .media_device_writes_fail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let view = query(&mut shell, "https://meet.example");
    assert_eq!(view.camera, None);
}

#[cfg(target_os = "windows")]
#[test]
fn the_site_list_is_bounded() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = ready(store.clone());
    for index in 0..MAX_MEDIA_DEVICE_SITES {
        assert!(choose(
            &mut shell,
            &format!("https://site{index}.example"),
            MediaDeviceKind::Microphone,
            label("Headset"),
        ));
    }
    assert!(!choose(
        &mut shell,
        "https://one-more.example",
        MediaDeviceKind::Microphone,
        label("Headset"),
    ));
    // A site already listed can still change.
    assert!(choose(
        &mut shell,
        "https://site0.example",
        MediaDeviceKind::Camera,
        label("Front Camera"),
    ));
}

#[cfg(target_os = "windows")]
#[test]
fn the_page_in_front_names_the_devices_of_its_own_site_only() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = ready(store);
    let item = active_id(&screen);
    navigate_and_commit(&mut shell, item, "https://meet.example/room");
    *engine.media_device_list.lock().unwrap() = Some(MediaDeviceList {
        labelled: true,
        cameras: vec![
            DeviceLabel::parse("Windows Virtual Camera").unwrap(),
            DeviceLabel::parse("Integrated Camera").unwrap(),
        ],
        microphones: vec![DeviceLabel::parse("Microphone Array").unwrap()],
        automatic_camera: Some(1),
    });
    let view = query(&mut shell, "https://meet.example");
    let devices = view.devices.unwrap();
    assert!(devices.labelled);
    assert_eq!(
        devices.automatic_camera.as_deref(),
        Some("Integrated Camera")
    );
    assert_eq!(devices.microphones, vec!["Microphone Array".to_owned()]);
    let asked = format!("media devices {item}");
    assert_eq!(engine.calls().iter().filter(|c| **c == asked).count(), 1);

    // Another site's settings never ask this page.
    let other = query(&mut shell, "https://other.example");
    assert!(other.devices.is_none());
    assert_eq!(engine.calls().iter().filter(|c| **c == asked).count(), 1);

    // A page that cannot answer leaves the list out.
    *engine.media_device_list.lock().unwrap() = None;
    assert!(query(&mut shell, "https://meet.example").devices.is_none());
}

#[cfg(target_os = "windows")]
#[test]
fn a_deleted_profile_forgets_its_choices() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, _screen) = ready(store);
    let profile = shell.windows.focused().unwrap().profile;
    assert!(choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Camera,
        label("Front Camera"),
    ));
    shell.apply_profile_tombstone(profile);
    assert!(!shell.media_device_sites.contains_key(&profile));
    assert_eq!(pushed(&engine).last().unwrap(), &(profile, Vec::new()));
}

#[cfg(not(target_os = "windows"))]
#[test]
fn the_system_chooses_devices_where_zephium_cannot() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = ready(store.clone());
    let item = active_id(&screen);
    navigate_and_commit(&mut shell, item, "https://meet.example/room");
    let view = query(&mut shell, "https://meet.example");
    assert!(!view.supported && view.devices.is_none());
    assert!(!choose(
        &mut shell,
        "https://meet.example",
        MediaDeviceKind::Camera,
        label("Front Camera"),
    ));
    assert!(store.media_device_sites.lock().unwrap().is_empty());
    assert!(!engine
        .calls()
        .iter()
        .any(|c| c.starts_with("media devices")));
}
