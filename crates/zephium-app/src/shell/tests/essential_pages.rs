//! Fork: the start page each Essential remembers (`fork.essential_pages`).
use super::*;

use super::super::essential_pages::ESSENTIAL_PAGES_SETTING;

/// Sets or clears `id` as an Essential, the way the sidebar does.
fn set_essential(shell: &mut Shell, id: ItemId, essential: bool) -> OperationDisposition {
    shell.handle_operation(Command::SetTabEssential {
        id,
        essential,
        before: None,
    })
}

/// The start pages the app setting holds, as JSON: an empty object when none.
fn saved_pages(store: &FakeStore) -> serde_json::Value {
    match store.app_setting(ESSENTIAL_PAGES_SETTING) {
        Some(text) => serde_json::from_str(&text).expect("the setting is JSON"),
        None => serde_json::json!({}),
    }
}

#[test]
fn adding_an_essential_saves_the_address_of_its_tab() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/");

    let added = set_essential(&mut shell, id, true);
    assert_ne!(added.outcome, OperationOutcome::Rejected);
    let pages = saved_pages(&store);
    let key = id.to_string();
    assert_eq!(pages[key.as_str()]["url"], "https://www.youtube.com/");
    assert!(pages[key.as_str()]["name"].is_null());
}

#[test]
fn adding_again_keeps_the_first_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/");
    set_essential(&mut shell, id, true);

    // The tab moves on, then the Essential is set again: a reorder.
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");
    let reordered = set_essential(&mut shell, id, true);
    assert_ne!(reordered.outcome, OperationOutcome::Rejected);
    let current = shell
        .items
        .tab(id)
        .and_then(|tab| tab.url.as_ref())
        .map(url::Url::as_str);
    assert_eq!(current, Some("https://www.youtube.com/watch?v=abc"));
    let pages = saved_pages(&store);
    let key = id.to_string();
    assert_eq!(pages[key.as_str()]["url"], "https://www.youtube.com/");
}

#[test]
fn removing_an_essential_forgets_its_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/");
    set_essential(&mut shell, id, true);
    let key = id.to_string();
    assert!(saved_pages(&store).get(key.as_str()).is_some());

    let removed = set_essential(&mut shell, id, false);
    assert_ne!(removed.outcome, OperationOutcome::Rejected);
    assert!(saved_pages(&store).get(key.as_str()).is_none());
}

#[test]
fn a_kept_catalog_site_saves_its_catalog_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);

    let kept = shell.handle_operation(Command::KeepSite("youtube".into()));
    assert_ne!(kept.outcome, OperationOutcome::Rejected);
    let pages = saved_pages(&store);
    let entries = pages.as_object().expect("a JSON object");
    assert_eq!(entries.len(), 1);
    let (key, entry) = entries.iter().next().expect("one entry");
    assert_eq!(entry["url"], "https://www.youtube.com/");
    assert!(entry["name"].is_null());
    let id = ItemId::parse(key).expect("an item id");
    let tab_url = shell
        .items
        .tab(id)
        .and_then(|tab| tab.url.as_ref())
        .map(url::Url::as_str);
    assert_eq!(tab_url, Some("https://www.youtube.com/"));
}

#[test]
fn a_private_window_saves_no_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Run("window.newPrivate".into()));
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/");

    let added = set_essential(&mut shell, id, true);
    assert_ne!(added.outcome, OperationOutcome::Rejected);
    assert!(store.app_setting(ESSENTIAL_PAGES_SETTING).is_none());
}

#[test]
fn the_start_page_is_the_kept_address_else_the_tab_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/");
    set_essential(&mut shell, id, true);
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");
    assert_eq!(
        shell.start_page_of(id).map(|url| url.to_string()),
        Some("https://www.youtube.com/".to_owned())
    );

    // A tab that is not an Essential has no kept address: its own page answers.
    shell.handle(Command::Open);
    let other = active_id(&screen);
    navigate_and_commit(&mut shell, other, "https://claude.ai/");
    assert_eq!(
        shell.start_page_of(other).map(|url| url.to_string()),
        Some("https://claude.ai/".to_owned())
    );
}

/// A new tab made an Essential while it shows `address`.
fn essential_on(shell: &mut Shell, screen: &Screen, address: &str) -> ItemId {
    shell.handle(Command::Open);
    let id = active_id(screen);
    navigate_and_commit(shell, id, address);
    set_essential(shell, id, true);
    id
}

/// The one Essential of the focused space, as it stands after a close.
fn sole_essential(shell: &Shell) -> ItemId {
    let space = shell.windows.focused().unwrap().space;
    let roots = shell.items.roots(Placement::Favorites { space });
    assert_eq!(roots.len(), 1, "one Essential after the close");
    roots[0]
}

#[test]
fn closing_an_essential_returns_it_to_its_start_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");

    shell.handle(Command::Close(id));

    let restored = sole_essential(&shell);
    assert_ne!(restored, id, "a closed view's id is never reused");
    let tab = shell.items.tab(restored).unwrap();
    assert!(!tab.has_view());
    assert_eq!(
        tab.url.as_ref().map(url::Url::as_str),
        Some("https://www.youtube.com/")
    );
    assert_eq!(tab.title, "YouTube");
    assert!(shell.items.tab(id).is_none());
}

#[test]
fn a_closed_essential_keeps_the_own_name_it_was_given() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://docs.example.org/");
    let start = url::Url::parse("https://docs.example.org/").expect("a valid address");
    shell.remember_essential(id, &start, Some("Team docs".into()));
    navigate_and_commit(&mut shell, id, "https://other.example/");

    shell.handle(Command::Close(id));

    let restored = sole_essential(&shell);
    let tab = shell.items.tab(restored).unwrap();
    assert_eq!(tab.title, "Team docs");
    assert_eq!(
        tab.url.as_ref().map(url::Url::as_str),
        Some("https://docs.example.org/")
    );
    let pages = saved_pages(&store);
    assert_eq!(pages[restored.to_string().as_str()]["name"], "Team docs");
}

#[test]
fn a_closed_essential_on_its_page_takes_the_page_title() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://docs.example.org/");
    shell.items.set_title(id, "Docs home".into());

    shell.handle(Command::Close(id));

    let tab = shell.items.tab(sole_essential(&shell)).unwrap();
    assert_eq!(tab.title, "Docs home");
}

#[test]
fn a_closed_essential_away_from_its_page_takes_its_host_when_no_title_fits() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://docs.example.org/");
    navigate_and_commit(&mut shell, id, "https://other.example/");

    shell.handle(Command::Close(id));

    let tab = shell.items.tab(sole_essential(&shell)).unwrap();
    assert_eq!(tab.title, "docs.example.org");
    assert_eq!(
        tab.url.as_ref().map(url::Url::as_str),
        Some("https://docs.example.org/")
    );
}

#[test]
fn closing_a_closed_essential_again_keeps_one_saved_start_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");
    shell.handle(Command::Close(id));
    let once = sole_essential(&shell);

    shell.handle(Command::Close(once));

    let twice = sole_essential(&shell);
    assert_ne!(twice, once);
    assert_eq!(shell.items.tab(twice).unwrap().title, "YouTube");
    let pages = saved_pages(&store);
    let entries = pages.as_object().expect("a JSON object");
    assert_eq!(entries.len(), 1);
    assert_eq!(
        pages[twice.to_string().as_str()]["url"],
        "https://www.youtube.com/"
    );
}

#[test]
fn closing_an_ordinary_tab_remembers_no_start_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://plain.example/");

    shell.handle(Command::Close(id));

    assert!(shell.items.tab(id).is_none());
    assert_eq!(shell.recently_closed.len(), 1);
    let space = shell.windows.focused().unwrap().space;
    assert!(shell.items.roots(Placement::Favorites { space }).is_empty());
    assert!(store.app_setting(ESSENTIAL_PAGES_SETTING).is_none());
}
