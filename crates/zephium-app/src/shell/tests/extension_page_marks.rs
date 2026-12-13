//! Fork (T-778): a tab showing an extension's own page wears the extension's toolbar icon, and
//! its address field is told the extension's name rather than shown the extension's id.
use super::extension_browser_surface::activate_profile;
use super::*;
use zephium_core::extensions::{
    ExtensionActionIcon, ExtensionActionRevision, ExtensionActionScope, ExtensionActionSnapshot,
    ExtensionActionSnapshotSettlement, ExtensionActionState, ExtensionRuntimeGeneration,
    ExtensionRuntimeInstance, EXTENSION_ACTION_ICON_RGBA_BYTES,
};
use zephium_core::ids::ExtensionInstallId;
use zephium_core::ports::engine::{WebExtensionLoad, WebExtensionLoaded};

const ID: &str = "nngceckbapebfimnlniiiahkandclblb";
const POPOUT: &str = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html";
const KEY: &str = "chrome-extension://nngceckbapebfimnlniiiahkandclblb";

fn load() -> WebExtensionLoad {
    WebExtensionLoad {
        install: ExtensionInstallId::from(1),
        extension_id: ID.into(),
        root: "/fixture/1".into(),
        external_native_messaging: false,
        native_messaging_grantable: false,
        permissions: vec![],
        match_patterns: vec![],
        start_background: false,
    }
}

/// The engine shows the committed page: the address the tab projects is the one presented.
fn present(shell: &mut Shell, tab: ItemId, url: &str) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(20_000);
    let navigation =
        NavigationPresentationId::from_raw(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    shell.handle(Command::Engine(presentation_pending(tab, navigation, url)));
    shell.handle(Command::Engine(presentation_ready(tab, navigation, url)));
}

/// A shell whose active tab's profile runs the extension under `name`, if any, with the tab
/// showing `url`.
fn shell_showing(name: Option<&str>, url: &str) -> (Shell, Screen, ItemId, ProfileId) {
    let (mut shell, _, screen) = setup();
    shell.handle(Command::Bootstrap);
    let tab = active_id(&screen);
    let profile = shell.profile_of_item(tab).unwrap();
    shell.set_web_extensions(profile, vec![load()]);
    if let Some(name) = name {
        shell.on_web_extension_settled(
            profile,
            ExtensionInstallId::from(1),
            Ok(WebExtensionLoaded {
                name: name.into(),
                version: "1".into(),
                options: None,
            }),
        );
    }
    shell.handle(Command::Navigate {
        id: tab,
        input: url.into(),
    });
    commit_url(&mut shell, tab, url);
    present(&mut shell, tab, url);
    (shell, screen, tab, profile)
}

/// The toolbar's actions for the active tab settle, the extension's drawn in `fill`, or
/// without an icon.
fn settle_toolbar(shell: &mut Shell, profile: ProfileId, tab: ItemId, fill: Option<u8>) {
    activate_profile(shell, profile);
    let _ = shell.sync_extension_browser_surfaces();
    let generation = shell
        .extension_browser_surfaces
        .published_surface(profile)
        .expect("the profile's browser surface")
        .generation();
    let runtime = ExtensionRuntimeInstance::new(
        profile,
        ExtensionInstallId::from(1),
        ExtensionRuntimeGeneration::INITIAL,
    );
    let action = ExtensionActionState::new(
        runtime,
        ExtensionActionScope::Tab(tab),
        ExtensionActionRevision::INITIAL,
        "Bitwarden",
        "",
        fill.map(|fill| {
            ExtensionActionIcon::from_rgba(vec![fill; EXTENSION_ACTION_ICON_RGBA_BYTES]).unwrap()
        }),
        true,
        true,
        false,
    )
    .unwrap();
    let snapshot = ExtensionActionSnapshot::new(profile, tab, generation, vec![action]).unwrap();
    shell.handle(Command::Engine(
        EngineEvent::ExtensionActionsSnapshotSettled {
            profile,
            tab,
            surface_generation: generation,
            settlement: ExtensionActionSnapshotSettlement::Applied(snapshot),
        },
    ));
}

fn projected(screen: &Screen, id: ItemId) -> TabView {
    last(screen)
        .tabs
        .into_iter()
        .find(|tab| tab.id == id.to_string())
        .expect("the tab's projection")
}

#[test]
fn an_extension_page_wears_its_toolbar_icon() {
    let (mut shell, screen, tab, profile) = shell_showing(Some("Bitwarden"), POPOUT);
    // Nothing to wear until the toolbar knows the extension's icon.
    assert_eq!(projected(&screen, tab).icon, None);

    settle_toolbar(&mut shell, profile, tab, Some(7));
    let icon = projected(&screen, tab).icon.expect("the extension's icon");
    assert_eq!(icon.origin, KEY);
    assert_eq!(
        Some(icon.revision.clone()),
        zephium_core::icon::revision(&[7; EXTENSION_ACTION_ICON_RGBA_BYTES])
    );

    // The toolbar redraws the icon (a vault that locks): the tab follows it.
    settle_toolbar(&mut shell, profile, tab, Some(9));
    let redrawn = projected(&screen, tab).icon.expect("the redrawn icon");
    assert_eq!(redrawn.origin, KEY);
    assert_ne!(redrawn.revision, icon.revision);
}

#[test]
fn the_extension_icon_is_kept_for_the_session_only() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let tab = active_id(&screen);
    let profile = shell.profile_of_item(tab).unwrap();
    shell.set_web_extensions(profile, vec![load()]);
    shell.on_web_extension_settled(
        profile,
        ExtensionInstallId::from(1),
        Ok(WebExtensionLoaded {
            name: "Bitwarden".into(),
            version: "1".into(),
            options: None,
        }),
    );
    shell.handle(Command::Navigate {
        id: tab,
        input: POPOUT.into(),
    });
    commit_url(&mut shell, tab, POPOUT);
    present(&mut shell, tab, POPOUT);
    settle_toolbar(&mut shell, profile, tab, Some(7));
    assert!(projected(&screen, tab).icon.is_some());
    assert!(
        store
            .icons
            .lock()
            .unwrap()
            .iter()
            .all(|(key, _)| key != KEY),
        "an extension's icon is never written to the profile's favicon store"
    );
}

#[test]
fn an_extension_without_a_toolbar_icon_leaves_the_tab_without_one() {
    let (mut shell, screen, tab, profile) = shell_showing(Some("Bitwarden"), POPOUT);
    settle_toolbar(&mut shell, profile, tab, None);
    assert_eq!(projected(&screen, tab).icon, None);
}

#[test]
fn another_page_does_not_borrow_the_extension_icon() {
    let (mut shell, screen, tab, profile) =
        shell_showing(Some("Bitwarden"), "https://example.com/");
    settle_toolbar(&mut shell, profile, tab, Some(7));
    assert!(projected(&screen, tab)
        .icon
        .is_none_or(|icon| icon.origin != KEY));
    assert_eq!(projected(&screen, tab).extension_name, None);
}

#[test]
fn the_address_field_is_told_the_extension_name() {
    let (_shell, screen, tab, _) = shell_showing(Some("Bitwarden"), POPOUT);
    let view = projected(&screen, tab);
    assert_eq!(view.url.as_deref(), Some(POPOUT), "the real address stays");
    assert_eq!(view.extension_name.as_deref(), Some("Bitwarden"));

    // A name made to read as some other address is shown as written, not reversed.
    let (_shell, screen, tab, _) = shell_showing(Some("\u{202E}moc.elgoog\u{202C}"), POPOUT);
    assert_eq!(
        projected(&screen, tab).extension_name.as_deref(),
        Some("moc.elgoog")
    );
}

#[test]
fn an_extension_that_is_not_running_is_not_named() {
    // Still loading: the address keeps the id as before.
    let (_shell, screen, tab, _) = shell_showing(None, POPOUT);
    assert_eq!(projected(&screen, tab).extension_name, None);

    // A different extension's page does not borrow this one's name.
    let other = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/page.html";
    let (_shell, screen, tab, _) = shell_showing(Some("Bitwarden"), other);
    assert_eq!(projected(&screen, tab).extension_name, None);
}
