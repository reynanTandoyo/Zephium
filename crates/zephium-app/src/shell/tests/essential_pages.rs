//! Fork: the start page each Essential remembers (`fork.essential_pages`).
use super::*;

use super::super::essential_pages::{EssentialPage, ESSENTIAL_PAGES_SETTING, MAX_PAGES};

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

/// A tab kept in Essentials the way a build before T-1311 left it: on
/// `address`, with no start page saved.
fn old_essential(shell: &mut Shell, address: &str) -> ItemId {
    let space = shell.windows.focused().unwrap().space;
    let id = ItemId::generate();
    assert!(shell.items.insert_unloaded_tab(
        id,
        Placement::Favorites { space },
        url::Url::parse(address).expect("a valid address"),
        "Video",
    ));
    id
}

fn restored_url(shell: &Shell, id: ItemId) -> Option<String> {
    shell
        .items
        .tab(id)
        .and_then(|tab| tab.url.as_ref())
        .map(|url| url.to_string())
}

#[test]
fn an_old_youtube_essential_starts_at_youtube_and_gets_an_entry() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = old_essential(&mut shell, "https://www.youtube.com/watch?v=abc");
    shell.persist();

    let (mut restarted, _engine, _screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(
        restored_url(&restarted, id).as_deref(),
        Some("https://www.youtube.com/")
    );
    assert!(!restarted.items.tab(id).unwrap().has_view());
    assert_eq!(restarted.items.tab(id).unwrap().title, "YouTube");
    let pages = saved_pages(&store);
    let key = id.to_string();
    assert_eq!(pages[key.as_str()]["url"], "https://www.youtube.com/");
    assert!(pages[key.as_str()]["name"].is_null());
}

#[test]
fn an_own_name_is_the_title_an_essential_starts_with() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = old_essential(&mut shell, "https://www.youtube.com/watch?v=abc");
    shell.persist();
    let text =
        format!("{{\"{id}\": {{\"url\": \"https://www.youtube.com/\", \"name\": \"Clips\"}}}}");
    store
        .settings
        .lock()
        .unwrap()
        .insert(ESSENTIAL_PAGES_SETTING.into(), text);

    let (mut restarted, _engine, _screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(
        restored_url(&restarted, id).as_deref(),
        Some("https://www.youtube.com/")
    );
    assert_eq!(restarted.items.tab(id).unwrap().title, "Clips");
    let pages = saved_pages(&store);
    assert_eq!(pages[id.to_string().as_str()]["name"], "Clips");
}

#[test]
fn an_old_essential_on_a_bare_host_gets_the_catalog_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = old_essential(&mut shell, "https://youtube.com/watch?v=abc");
    shell.persist();

    let (mut restarted, _engine, _screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(
        restored_url(&restarted, id).as_deref(),
        Some("https://www.youtube.com/")
    );
    let pages = saved_pages(&store);
    assert_eq!(
        pages[id.to_string().as_str()]["url"],
        "https://www.youtube.com/"
    );
}

#[test]
fn an_old_essential_from_no_catalog_keeps_its_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = old_essential(&mut shell, "https://docs.example.org/page/7");
    shell.persist();

    let (mut restarted, _engine, _screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(
        restored_url(&restarted, id).as_deref(),
        Some("https://docs.example.org/page/7")
    );
    let pages = saved_pages(&store);
    assert_eq!(
        pages[id.to_string().as_str()]["url"],
        "https://docs.example.org/page/7"
    );
}

#[test]
fn an_entry_whose_tab_is_gone_is_dropped() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.persist();
    let gone = ItemId::generate();
    let text = format!("{{\"{gone}\": {{\"url\": \"https://claude.ai/\", \"name\": null}}}}");
    store
        .settings
        .lock()
        .unwrap()
        .insert(ESSENTIAL_PAGES_SETTING.into(), text);

    let (mut restarted, _engine, _screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(saved_pages(&store), serde_json::json!({}));
    assert!(restarted.essential_pages.get(gone).is_none());
}

#[test]
fn an_essential_in_front_starts_at_its_start_page() {
    let store = Arc::new(FakeStore::default());
    store
        .settings
        .lock()
        .unwrap()
        .insert("tabs.startup".into(), "continue".into());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = old_essential(&mut shell, "https://www.youtube.com/watch?v=abc");
    shell.handle(Command::Activate(id));
    shell.persist();

    let (mut restarted, engine, screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(active_id(&screen), id);
    assert_eq!(
        restored_url(&restarted, id).as_deref(),
        Some("https://www.youtube.com/")
    );
    assert!(restarted.items.tab(id).unwrap().has_view());
    let calls = engine.calls();
    assert!(calls
        .iter()
        .any(|call| call.contains("https://www.youtube.com/")));
    assert!(calls.iter().all(|call| !call.contains("watch?v=abc")));
}

#[test]
fn a_second_start_changes_nothing() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = old_essential(&mut shell, "https://www.youtube.com/watch?v=abc");
    shell.persist();

    let (mut first, _engine, _screen) = setup_with(store.clone());
    first.handle(Command::Bootstrap);
    let saved = store.app_setting(ESSENTIAL_PAGES_SETTING);
    first.persist();

    let (mut second, _engine, _screen) = setup_with(store.clone());
    second.handle(Command::Bootstrap);

    assert_eq!(store.app_setting(ESSENTIAL_PAGES_SETTING), saved);
    assert_eq!(
        restored_url(&second, id).as_deref(),
        Some("https://www.youtube.com/")
    );
    assert!(second.essential_pages.get(id).is_some());
}

#[test]
fn a_blank_essential_stays_blank_and_gets_no_start_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let space = shell.windows.focused().unwrap().space;
    let id = ItemId::generate();
    assert!(shell.items.insert_tab(id, Placement::Favorites { space }));
    shell.persist();

    let (mut restarted, _engine, _screen) = setup_with(store.clone());
    restarted.handle(Command::Bootstrap);

    assert_eq!(restored_url(&restarted, id), None);
    assert!(restarted.essential_pages.get(id).is_none());
    assert_eq!(saved_pages(&store), serde_json::json!({}));
}

/// A meeting address Calendar sends for Teams.
const MEETING_LINK: &str =
    "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0";

#[test]
fn a_youtube_essential_on_a_video_is_not_kept_a_second_time() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");
    let space = shell.windows.focused().unwrap().space;
    let before = shell.items.roots(Placement::Favorites { space }).len();

    let again = shell.handle_operation(Command::KeepSite("youtube".into()));

    assert_eq!(again.outcome, OperationOutcome::NoOp);
    assert_eq!(
        shell.items.roots(Placement::Favorites { space }).len(),
        before
    );
}

#[test]
fn an_imported_essential_on_a_kept_start_page_is_not_kept_twice() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");
    let space = shell.windows.focused().unwrap().space;
    let site = crate::ImportedSite {
        url: "https://www.youtube.com/".into(),
        title: "YouTube".into(),
    };

    let added = shell.keep_imported_sites(space, vec![site]);

    assert_eq!(added, 0);
    assert_eq!(shell.items.roots(Placement::Favorites { space }).len(), 1);
}

#[test]
fn a_catalog_site_on_a_video_is_let_go_by_its_start_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    shell.handle(Command::Close(id));
    let restored = sole_essential(&shell);
    // Closed and never opened, its tab is now on a video: only the start page
    // still names it as YouTube.
    let video = url::Url::parse("https://www.youtube.com/watch?v=abc").expect("a valid address");
    assert!(shell.items.set_unloaded_url(restored, video));
    let space = shell.windows.focused().unwrap().space;

    let released = shell.handle_operation(Command::ReleaseSite("youtube".into()));

    assert_ne!(released.outcome, OperationOutcome::Rejected);
    assert!(shell.items.roots(Placement::Favorites { space }).is_empty());
    assert_eq!(saved_pages(&store), serde_json::json!({}));
}

#[test]
fn a_kept_running_essential_stays_marked_on_another_host_and_after_a_close() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://teams.microsoft.com/");
    let marked = shell.handle_operation(Command::SetEssentialKeepAlive { id, keep: true });
    assert_ne!(marked.outcome, OperationOutcome::Rejected);
    assert!(shell.keep_alive_essential(id));

    navigate_and_commit(
        &mut shell,
        id,
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
    );
    assert!(
        shell.keep_alive_essential(id),
        "a sign-in page keeps the mark"
    );

    shell.handle(Command::Close(id));
    assert!(
        shell.keep_alive_essential(sole_essential(&shell)),
        "a closed Essential keeps the mark"
    );
}

#[test]
fn the_teams_essential_on_a_sign_in_page_still_takes_the_meeting() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = sole_essential(&shell);
    shell.handle(Command::Activate(teams));
    navigate_and_commit(
        &mut shell,
        teams,
        "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
    );

    let opened = shell.handle_operation(Command::OpenMeetingUrl(MEETING_LINK.into()));

    assert_ne!(opened.outcome, OperationOutcome::Rejected);
    assert_eq!(shell.windows.focused().unwrap().active, Some(teams));
    assert!(engine
        .calls()
        .iter()
        .any(|call| call == &format!("navigate {teams} {MEETING_LINK}")));
}

/// The edit is saved. `Deferred` is saved too: only the redraw of the window
/// is still on its way to the engine.
fn assert_saved(edited: &OperationDisposition) {
    assert!(
        matches!(
            edited.outcome,
            OperationOutcome::Applied | OperationOutcome::Deferred
        ),
        "{edited:?}"
    );
}

/// Edits the own name and start page of `id` as the Edit window does.
fn edit(shell: &mut Shell, id: ItemId, name: &str, url: &str) -> OperationDisposition {
    shell.handle_operation(Command::EditEssential {
        id,
        name: name.into(),
        url: url.into(),
    })
}

#[test]
fn editing_a_closed_essential_opens_the_new_address() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);

    let edited = edit(&mut shell, closed, "Claude", "https://claude.ai/");

    assert_saved(&edited);
    assert_eq!(
        restored_url(&shell, closed).as_deref(),
        Some("https://claude.ai/")
    );
    let pages = saved_pages(&store);
    assert_eq!(
        pages[closed.to_string().as_str()]["url"],
        "https://claude.ai/"
    );
    assert_eq!(pages[closed.to_string().as_str()]["name"], "Claude");

    shell.handle(Command::Activate(closed));
    assert!(engine
        .calls()
        .iter()
        .any(|call| call.starts_with(&format!("create {closed} https://claude.ai/"))));
}

#[test]
fn editing_a_running_essential_does_not_navigate_and_counts_after_it_closes() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");

    let edited = edit(&mut shell, id, "", "https://claude.ai/");

    assert_saved(&edited);
    assert!(engine
        .calls()
        .iter()
        .all(|call| !call.contains("claude.ai")));
    assert_eq!(
        restored_url(&shell, id).as_deref(),
        Some("https://www.youtube.com/")
    );

    shell.handle(Command::Close(id));

    let restored = sole_essential(&shell);
    assert_eq!(
        restored_url(&shell, restored).as_deref(),
        Some("https://claude.ai/")
    );
}

#[test]
fn editing_to_the_same_name_and_address_changes_nothing() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    let before = saved_pages(&store);

    let same = edit(&mut shell, id, "", "https://www.youtube.com/");

    assert_eq!(same.outcome, OperationOutcome::NoOp);
    assert_eq!(same.reason, OperationReason::StateUnchanged);
    assert_eq!(saved_pages(&store), before);
}

#[test]
fn a_javascript_address_is_refused_and_changes_nothing() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);
    let before = saved_pages(&store);

    let refused = edit(&mut shell, closed, "Bad", "javascript:alert(1)");

    assert_eq!(refused.outcome, OperationOutcome::Rejected);
    assert_eq!(refused.reason, OperationReason::InvalidInput);
    assert_eq!(saved_pages(&store), before);
    assert_eq!(
        restored_url(&shell, closed).as_deref(),
        Some("https://www.youtube.com/")
    );
}

#[test]
fn an_ordinary_tab_cannot_be_edited_as_an_essential() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://plain.example/");

    let refused = edit(&mut shell, id, "Plain", "https://claude.ai/");

    assert_eq!(refused.outcome, OperationOutcome::Rejected);
    assert_eq!(refused.reason, OperationReason::InvalidInput);
    assert!(store.app_setting(ESSENTIAL_PAGES_SETTING).is_none());
    assert_eq!(
        restored_url(&shell, id).as_deref(),
        Some("https://plain.example/")
    );
}

#[test]
fn a_private_window_neither_edits_nor_adds_an_essential() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    let before = saved_pages(&store);
    shell.handle(Command::Run("window.newPrivate".into()));

    let edited = edit(&mut shell, id, "Mine", "https://claude.ai/");
    assert_eq!(edited.outcome, OperationOutcome::Rejected);
    assert_eq!(edited.reason, OperationReason::InvalidScope);

    let added = shell.handle_operation(Command::AddEssential {
        url: "https://claude.ai/".into(),
    });
    assert_eq!(added.outcome, OperationOutcome::Rejected);
    assert_eq!(added.reason, OperationReason::InvalidScope);
    assert_eq!(saved_pages(&store), before);
}

#[test]
fn adding_the_same_address_twice_adds_one_essential() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let space = shell.windows.focused().unwrap().space;
    let add = |shell: &mut Shell| {
        shell.handle_operation(Command::AddEssential {
            url: "https://claude.ai/".into(),
        })
    };

    let first = add(&mut shell);
    assert_eq!(first.outcome, OperationOutcome::Applied);
    assert_eq!(first.reason, OperationReason::MutationApplied);
    let again = add(&mut shell);
    assert_eq!(again.outcome, OperationOutcome::NoOp);
    assert_eq!(again.reason, OperationReason::StateUnchanged);

    let roots = shell.items.roots(Placement::Favorites { space });
    assert_eq!(roots.len(), 1);
    let tab = shell.items.tab(roots[0]).unwrap();
    assert_eq!(tab.title, "claude.ai");
    assert_eq!(
        restored_url(&shell, roots[0]).as_deref(),
        Some("https://claude.ai/")
    );
    assert_eq!(
        saved_pages(&store).as_object().map(|map| map.len()),
        Some(1)
    );
}

#[test]
fn adding_a_javascript_address_is_refused() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);

    let refused = shell.handle_operation(Command::AddEssential {
        url: "javascript:alert(1)".into(),
    });

    assert_eq!(refused.outcome, OperationOutcome::Rejected);
    assert_eq!(refused.reason, OperationReason::InvalidInput);
    assert!(store.app_setting(ESSENTIAL_PAGES_SETTING).is_none());
}

/// The Essential view a start page and own name make.
fn essential_view(start_url: &str, name: Option<&str>) -> zephium_ipc::EssentialView {
    zephium_ipc::EssentialView {
        start_url: start_url.into(),
        name: name.map(str::to_owned),
    }
}

/// The tab `id` as the screen holds it last.
fn projected_tab(screen: &Screen, id: ItemId) -> zephium_ipc::TabView {
    let id = id.to_string();
    last(screen)
        .tabs
        .into_iter()
        .find(|tab| tab.id == id)
        .expect("the tab is projected")
}

/// The start page and own name the screen holds for `id`.
fn projected_essential(screen: &Screen, id: ItemId) -> Option<zephium_ipc::EssentialView> {
    projected_tab(screen, id).essential
}

#[test]
fn an_essential_projects_its_start_page_and_own_name() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    navigate_and_commit(&mut shell, id, "https://www.youtube.com/watch?v=abc");

    let edited = edit(&mut shell, id, "Clips", "https://www.youtube.com/");

    assert_saved(&edited);
    assert_eq!(
        projected_essential(&screen, id),
        Some(essential_view("https://www.youtube.com/", Some("Clips")))
    );
}

#[test]
fn an_ordinary_tab_projects_no_essential() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    shell.handle(Command::Open);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://plain.example/");

    assert_eq!(projected_tab(&screen, id).essential, None);
}

#[test]
fn an_edit_is_projected_at_once_and_follows_the_closed_essential() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    assert_eq!(
        projected_essential(&screen, id),
        Some(essential_view("https://www.youtube.com/", None))
    );

    let edited = edit(&mut shell, id, "Claude", "https://claude.ai/");

    assert_saved(&edited);
    assert_eq!(
        projected_essential(&screen, id),
        Some(essential_view("https://claude.ai/", Some("Claude")))
    );

    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);
    assert_eq!(
        projected_essential(&screen, closed),
        Some(essential_view("https://claude.ai/", Some("Claude")))
    );
}

#[test]
fn a_closed_essential_takes_the_title_of_its_new_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    assert!(shell.items.set_title(id, "YouTube".into()));
    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);
    assert_eq!(shell.items.tab(closed).unwrap().title, "YouTube");

    let edited = edit(&mut shell, closed, "", "https://example.org/");

    assert_saved(&edited);
    assert_eq!(
        restored_url(&shell, closed).as_deref(),
        Some("https://example.org/")
    );
    assert_eq!(shell.items.tab(closed).unwrap().title, "example.org");
}

#[test]
fn a_closed_essential_with_a_name_takes_the_name_not_the_new_page() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);

    let edited = edit(&mut shell, closed, "Docs", "https://example.org/");

    assert_saved(&edited);
    assert_eq!(shell.items.tab(closed).unwrap().title, "Docs");
}

#[test]
fn a_running_essential_keeps_its_title_when_its_address_changes() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    let title = shell.items.tab(id).unwrap().title.clone();

    let edited = edit(&mut shell, id, "", "https://example.org/");

    assert_saved(&edited);
    assert_eq!(shell.items.tab(id).unwrap().title, title);
}

#[test]
fn a_removed_own_name_is_not_kept_as_the_title_of_a_closed_essential() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);
    edit(&mut shell, closed, "Clips", "https://www.youtube.com/");
    assert_eq!(shell.items.tab(closed).unwrap().title, "Clips");

    let edited = edit(&mut shell, closed, "", "https://www.youtube.com/");

    assert_saved(&edited);
    assert_eq!(shell.items.tab(closed).unwrap().title, "YouTube");
}

#[test]
fn an_essential_without_an_entry_is_refused_when_the_list_is_full() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = essential_on(&mut shell, &screen, "https://www.youtube.com/");
    assert!(shell.items.set_title(id, "YouTube".into()));
    shell.handle(Command::Close(id));
    let closed = sole_essential(&shell);
    shell.essential_pages.remove(closed);
    for index in 0..MAX_PAGES {
        let page = EssentialPage {
            url: url::Url::parse(&format!("https://site{index}.example/"))
                .expect("a valid address"),
            name: None,
        };
        assert!(shell.essential_pages.set(ItemId::generate(), page));
    }
    let before = shell.essential_pages.clone();
    let saved = saved_pages(&store);

    let refused = edit(&mut shell, closed, "Claude", "https://claude.ai/");

    assert_eq!(refused.outcome, OperationOutcome::Rejected);
    assert_eq!(refused.reason, OperationReason::ItemLimitReached);
    assert_eq!(shell.essential_pages, before);
    assert_eq!(saved_pages(&store), saved);
    assert_eq!(
        restored_url(&shell, closed).as_deref(),
        Some("https://www.youtube.com/")
    );
    assert_eq!(shell.items.tab(closed).unwrap().title, "YouTube");
}
