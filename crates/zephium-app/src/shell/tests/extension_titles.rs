//! Fork (T-763): a tab showing an extension's own page is named by the page or the extension,
//! never by the extension's id.
use super::*;
use zephium_core::ids::ExtensionInstallId;
use zephium_core::ports::engine::{WebExtensionLoad, WebExtensionLoaded};

const ID: &str = "nngceckbapebfimnlniiiahkandclblb";
const POPOUT: &str = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html";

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

/// A shell whose active tab's profile runs the extension under `name`, if any.
fn shell_running(name: Option<&str>) -> (Shell, ItemId) {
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
    (shell, tab)
}

fn commit(shell: &mut Shell, id: ItemId, url: &str) {
    shell.handle(Command::Engine(EngineEvent::UrlChanged {
        id,
        url: url.into(),
    }));
}

fn retitle(shell: &mut Shell, id: ItemId, title: &str) {
    shell.handle(Command::Engine(EngineEvent::TitleChanged {
        id,
        title: title.into(),
    }));
}

/// The title the shell holds for the tab, which chrome, history and search are given.
fn title(shell: &Shell, id: ItemId) -> String {
    shell.items.tab(id).unwrap().title.clone()
}

#[test]
fn an_extension_page_is_named_by_its_extension_until_it_has_a_title() {
    let (mut shell, tab) = shell_running(Some("Bitwarden Password Manager"));
    commit(&mut shell, tab, POPOUT);
    assert_eq!(title(&shell, tab), "Bitwarden Password Manager");
    // The page's own title wins once it has one.
    retitle(&mut shell, tab, "Unlock your vault");
    assert_eq!(title(&shell, tab), "Unlock your vault");
}

#[test]
fn a_missing_title_or_the_address_in_its_place_shows_the_extension_name() {
    for stand_in in [
        "",
        "Untitled",
        ID,
        POPOUT,
        &POPOUT["chrome-extension://".len()..],
    ] {
        let (mut shell, tab) = shell_running(Some("Bitwarden"));
        commit(&mut shell, tab, POPOUT);
        retitle(&mut shell, tab, "Passkey");
        retitle(&mut shell, tab, stand_in);
        assert_eq!(title(&shell, tab), "Bitwarden", "{stand_in:?}");
    }
}

#[test]
fn an_extension_that_is_not_running_leaves_the_address_label() {
    // Still loading: no name to give, so the neutral label stands as before.
    let (mut shell, tab) = shell_running(None);
    commit(&mut shell, tab, POPOUT);
    assert_eq!(title(&shell, tab), ID);

    // Failed to start: the same.
    let (mut shell, tab) = shell_running(None);
    let profile = shell.profile_of_item(tab).unwrap();
    shell.on_web_extension_settled(profile, ExtensionInstallId::from(1), Err("broken".into()));
    commit(&mut shell, tab, POPOUT);
    assert_eq!(title(&shell, tab), ID);
}

#[test]
fn a_manifest_without_a_name_does_not_name_the_tab_by_its_id_twice() {
    // The engine falls back to the id for a nameless manifest; that is no name.
    let (mut shell, tab) = shell_running(Some(ID));
    commit(&mut shell, tab, POPOUT);
    assert_eq!(title(&shell, tab), ID);
    retitle(&mut shell, tab, "Vault");
    assert_eq!(title(&shell, tab), "Vault");
}

#[test]
fn another_extension_or_an_ordinary_page_keeps_its_own_label() {
    let (mut shell, tab) = shell_running(Some("Bitwarden"));
    // A different extension's page: this one's name is not borrowed.
    let other = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/page.html";
    commit(&mut shell, tab, other);
    assert_eq!(title(&shell, tab), "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    // An ordinary page whose title happens to be empty is untouched.
    commit(&mut shell, tab, "https://example.com/");
    retitle(&mut shell, tab, "");
    assert_eq!(title(&shell, tab), "Untitled");
}
