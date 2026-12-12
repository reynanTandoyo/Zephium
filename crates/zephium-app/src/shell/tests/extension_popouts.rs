//! Fork (T-796): closing an extension popout opened as a tab hands the window back to the tab
//! that asked for it, not to the closed tab's neighbour.
use super::*;
use zephium_core::ids::ExtensionInstallId;
use zephium_core::ports::engine::{WebExtensionLoad, WebExtensionLoaded};

const POPOUT: &str = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html?uilocation=popout&singleActionPopout=vault_Fido2Popout_s1#/fido2?sessionId=s1";

/// GitHub, then Example Domains after it; GitHub is showing.
fn two_tabs() -> (Shell, Screen, ItemId, ItemId) {
    let (mut shell, _, screen) = setup();
    shell.handle(Command::Bootstrap);
    let github = active_id(&screen);
    navigate_and_commit(&mut shell, github, "github.com");
    shell.handle(Command::Open);
    let neighbour = active_id(&screen);
    navigate_and_commit(&mut shell, neighbour, "example.com");
    shell.handle(Command::Activate(github));
    assert_eq!(active_id(&screen), github);
    (shell, screen, github, neighbour)
}

/// `opener` asks for a new window showing `url`; the tab that opens for it shows it.
fn popout_from(shell: &mut Shell, screen: &Screen, opener: ItemId, url: &str) -> ItemId {
    shell.handle(Command::Engine(EngineEvent::NewWindowRequested {
        id: opener,
        url: url.into(),
    }));
    let popout = active_id(screen);
    assert_ne!(popout, opener);
    commit_url(shell, popout, url);
    popout
}

#[test]
fn closing_an_extension_popout_returns_to_the_tab_that_opened_it() {
    let (mut shell, screen, github, neighbour) = two_tabs();
    let popout = popout_from(&mut shell, &screen, github, POPOUT);
    assert_ne!(popout, neighbour);
    // The popout sits after Example Domains, which the ordinary rule would pick.
    let space = shell.windows.focused().unwrap().space;
    assert_eq!(shell.regular_tabs(space), vec![github, neighbour, popout]);
    shell.handle(Command::Close(popout));
    assert!(shell.items.get(popout).is_none());
    assert_eq!(active_id(&screen), github);
    assert!(shell.extension_popout_openers.is_empty());
}

#[test]
fn a_popout_closed_by_its_page_or_extension_also_returns_to_its_opener() {
    let (mut shell, screen, github, _) = two_tabs();
    let profile = shell.profile_of_item(github).unwrap();
    let install = ExtensionInstallId::from(1);
    shell.set_web_extensions(
        profile,
        vec![WebExtensionLoad {
            install,
            extension_id: "nngceckbapebfimnlniiiahkandclblb".into(),
            root: "/fixture/1".into(),
            external_native_messaging: false,
            native_messaging_grantable: false,
            permissions: vec![],
            match_patterns: vec![],
            start_background: false,
        }],
    );
    shell.on_web_extension_settled(
        profile,
        install,
        Ok(WebExtensionLoaded {
            name: "Bitwarden".into(),
            version: "1".into(),
            options: None,
        }),
    );
    let popout = popout_from(&mut shell, &screen, github, POPOUT);
    // window.close() in the page, or the extension removing its popout window.
    shell.handle(Command::Engine(EngineEvent::NativeTabCloseRequested {
        id: popout,
    }));
    assert!(shell.items.get(popout).is_none());
    assert_eq!(active_id(&screen), github);
}

#[test]
fn an_ordinary_popup_keeps_the_person_s_after_close_choice() {
    let (mut shell, screen, github, neighbour) = two_tabs();
    let popup = popout_from(&mut shell, &screen, github, "https://wikipedia.org/");
    assert!(shell.extension_popout_openers.is_empty());
    shell.handle(Command::Close(popup));
    assert_eq!(active_id(&screen), neighbour);
}

#[test]
fn a_popout_taken_to_a_web_page_is_closed_like_any_tab() {
    let (mut shell, screen, github, neighbour) = two_tabs();
    let popout = popout_from(&mut shell, &screen, github, POPOUT);
    commit_url(&mut shell, popout, "https://example.org/");
    shell.handle(Command::Close(popout));
    assert_eq!(active_id(&screen), neighbour);
    assert!(shell.extension_popout_openers.is_empty());
}

#[test]
fn a_popout_whose_opener_closed_hands_over_by_the_ordinary_rule() {
    let (mut shell, screen, github, neighbour) = two_tabs();
    let popout = popout_from(&mut shell, &screen, github, POPOUT);
    shell.handle(Command::Close(github));
    // Closing a tab that is not showing changes nothing on screen.
    assert_eq!(active_id(&screen), popout);
    shell.handle(Command::Close(popout));
    assert_eq!(active_id(&screen), neighbour);
    assert!(shell.extension_popout_openers.is_empty());
}

#[test]
fn closing_a_popout_that_is_not_showing_leaves_the_active_tab() {
    let (mut shell, screen, github, neighbour) = two_tabs();
    let popout = popout_from(&mut shell, &screen, github, POPOUT);
    shell.handle(Command::Activate(neighbour));
    shell.handle(Command::Close(popout));
    assert_eq!(active_id(&screen), neighbour);
    assert!(shell.extension_popout_openers.is_empty());
}
