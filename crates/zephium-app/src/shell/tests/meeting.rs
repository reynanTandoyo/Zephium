//! Fork (T-604): a meeting address from Calendar goes to the Teams Essential,
//! a new tab or the Teams app by `calendar.teams_join_target`, never drops a
//! call in progress and never leaves a private window.

use super::*;
use zephium_core::ports::engine::{CaptureDeviceState, MediaCaptureState};

const MEETING: &str = "https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0";

fn browsed(setting: Option<&str>) -> (Shell, Arc<FakeEngine>, Screen) {
    let store = Arc::new(FakeStore::default());
    if let Some(value) = setting {
        store.set_app_setting("calendar.teams_join_target".into(), value.into());
    }
    let (mut shell, engine, screen) = setup_with(store);
    shell.handle(Command::Bootstrap);
    (shell, engine, screen)
}

fn space(shell: &Shell) -> SpaceId {
    shell.windows.focused().unwrap().space
}

fn teams_tab(shell: &Shell) -> Option<ItemId> {
    shell
        .items
        .roots(Placement::Favorites {
            space: space(shell),
        })
        .iter()
        .copied()
        .find(|id| {
            shell
                .items
                .tab(*id)
                .and_then(|tab| tab.url.as_ref())
                .is_some_and(|url| url.host_str() == Some("teams.microsoft.com"))
        })
}

fn url_of(shell: &Shell, id: ItemId) -> String {
    shell
        .items
        .tab(id)
        .and_then(|tab| tab.url.as_ref())
        .map(ToString::to_string)
        .unwrap_or_default()
}

/// The engine was told to show `url` in tab `id`, by creating its view or by
/// navigating it.
fn heads_to(engine: &FakeEngine, id: ItemId, url: &str) -> bool {
    engine.calls().iter().any(|call| {
        call == &format!("navigate {id} {url}") || call.starts_with(&format!("create {id} {url} "))
    })
}

fn tab_count(shell: &Shell) -> usize {
    let space = space(shell);
    [
        Placement::Favorites { space },
        Placement::Space {
            space,
            section: SpaceSection::Pinned,
        },
        Placement::Space {
            space,
            section: SpaceSection::Today,
        },
    ]
    .into_iter()
    .map(|placement| shell.items.roots(placement).len())
    .sum()
}

fn active(shell: &Shell) -> Option<ItemId> {
    shell.windows.focused().unwrap().active
}

fn open(shell: &mut Shell, url: &str) -> OperationDisposition {
    shell.handle_operation(Command::OpenMeetingUrl(url.into()))
}

fn start_call(shell: &mut Shell, id: ItemId) {
    shell.handle(Command::Activate(id));
    navigate_and_commit(shell, id, "https://teams.microsoft.com/v2/");
    let navigation = shell.presentation.presented_navigations[&id].0;
    shell.handle(Command::Engine(EngineEvent::MediaCaptureChanged {
        id,
        navigation,
        state: MediaCaptureState {
            camera: CaptureDeviceState::Active,
            microphone: CaptureDeviceState::Muted,
        },
    }));
    assert!(shell.items.tab(id).unwrap().capture.is_some());
}

#[test]
fn an_idle_teams_essential_is_woken_and_taken_to_the_meeting() {
    let (mut shell, engine, _screen) = browsed(None);
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).expect("Teams kept");
    assert!(!shell.items.tab(teams).unwrap().has_view());
    let before = tab_count(&shell);

    let opened = open(&mut shell, MEETING);

    assert_ne!(opened.outcome, OperationOutcome::Rejected);
    assert_eq!(active(&shell), Some(teams));
    assert!(heads_to(&engine, teams, MEETING));
    assert_eq!(tab_count(&shell), before, "no second tab");
}

#[test]
fn the_teams_v2_host_is_a_teams_meeting_too() {
    let (mut shell, engine, _screen) = browsed(Some("essential"));
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).unwrap();
    let v2 = "https://teams.cloud.microsoft/meet/9876543210?p=abc";
    open(&mut shell, v2);
    assert_eq!(active(&shell), Some(teams));
    assert!(heads_to(&engine, teams, v2));
}

#[test]
fn a_second_meeting_never_replaces_a_call_in_progress() {
    let (mut shell, engine, _screen) = browsed(None);
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).unwrap();
    start_call(&mut shell, teams);
    let call_page = url_of(&shell, teams);
    shell.handle(Command::Open);
    let elsewhere = active(&shell).unwrap();
    let before = tab_count(&shell);

    open(&mut shell, MEETING);

    assert_eq!(
        url_of(&shell, teams),
        call_page,
        "the call page is untouched"
    );
    assert!(!heads_to(&engine, teams, MEETING));
    assert_eq!(tab_count(&shell), before + 1);
    let now = active(&shell).unwrap();
    assert_ne!(now, teams);
    assert_ne!(now, elsewhere);
    assert!(heads_to(&engine, now, MEETING));
}

#[test]
fn without_a_kept_teams_site_the_meeting_opens_in_a_new_tab() {
    let (mut shell, engine, _screen) = browsed(None);
    assert_eq!(teams_tab(&shell), None);
    let before = tab_count(&shell);
    open(&mut shell, MEETING);
    assert_eq!(tab_count(&shell), before + 1);
    assert!(heads_to(&engine, active(&shell).unwrap(), MEETING));
}

#[test]
fn a_private_window_keeps_the_meeting_inside_itself() {
    let (mut shell, engine, _screen) = browsed(None);
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).unwrap();
    let kept_url = url_of(&shell, teams);
    shell.handle(Command::Run("window.newPrivate".into()));
    assert!(shell.private_shown());

    open(&mut shell, MEETING);

    assert!(shell.private_shown(), "still private");
    assert_eq!(
        url_of(&shell, teams),
        kept_url,
        "the regular Essential is untouched"
    );
    assert!(!heads_to(&engine, teams, MEETING));
    assert_ne!(active(&shell), Some(teams));
    assert!(heads_to(&engine, active(&shell).unwrap(), MEETING));
}

#[test]
fn a_new_tab_choice_leaves_the_essential_alone() {
    let (mut shell, engine, _screen) = browsed(Some("new_tab"));
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).unwrap();
    let before = tab_count(&shell);
    open(&mut shell, MEETING);
    assert!(!heads_to(&engine, teams, MEETING));
    assert_eq!(tab_count(&shell), before + 1);
    assert!(heads_to(&engine, active(&shell).unwrap(), MEETING));
}

#[test]
fn the_desktop_app_choice_hands_a_msteams_link_over_and_opens_no_tab() {
    let (mut shell, engine, _screen) = browsed(Some("desktop_app"));
    let before = tab_count(&shell);
    let opened = open(&mut shell, MEETING);
    assert_eq!(opened.outcome, OperationOutcome::Deferred);
    assert_eq!(tab_count(&shell), before);
    assert!(engine.calls().contains(
        &"open-app msteams://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0"
            .to_string()
    ));
}

#[test]
fn the_desktop_app_choice_falls_back_to_a_tab_where_there_is_no_app_link() {
    let (mut shell, engine, _screen) = browsed(Some("desktop_app"));
    let before = tab_count(&shell);
    let live = "https://teams.live.com/meet/9876543210";
    open(&mut shell, live);
    assert!(!engine
        .calls()
        .iter()
        .any(|call| call.starts_with("open-app ")));
    assert_eq!(tab_count(&shell), before + 1);
    assert!(heads_to(&engine, active(&shell).unwrap(), live));
}

#[test]
fn an_unknown_setting_means_the_essential() {
    let (mut shell, _engine, _screen) = browsed(Some("somewhere"));
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).unwrap();
    open(&mut shell, MEETING);
    assert_eq!(active(&shell), Some(teams));
}

#[test]
fn other_services_open_in_a_new_tab_whatever_the_setting() {
    let (mut shell, engine, _screen) = browsed(Some("essential"));
    shell.handle_operation(Command::KeepSite("teams".into()));
    let teams = teams_tab(&shell).unwrap();
    for link in [
        "https://meet.google.com/abc-defg-hij",
        "https://acme.zoom.us/j/123456",
    ] {
        let before = tab_count(&shell);
        open(&mut shell, link);
        assert_eq!(tab_count(&shell), before + 1, "{link}");
        assert!(heads_to(&engine, active(&shell).unwrap(), link), "{link}");
        assert!(!heads_to(&engine, teams, link), "{link}");
    }
    assert!(!engine
        .calls()
        .iter()
        .any(|call| call.starts_with("open-app ")));
}

#[test]
fn malformed_or_unsafe_addresses_are_refused_and_change_nothing() {
    let (mut shell, engine, _screen) = browsed(None);
    shell.handle_operation(Command::KeepSite("teams".into()));
    let before = tab_count(&shell);
    let long = format!("https://teams.microsoft.com/meet/{}", "a".repeat(3000));
    for bad in [
        "",
        "not a url",
        "http://teams.microsoft.com/meet/1",
        "javascript:alert(1)",
        "msteams://teams.microsoft.com/l/meetup-join/x",
        "file:///c:/windows/system32/calc.exe",
        "https://user:pw@teams.microsoft.com/meet/1",
        "https://",
        long.as_str(),
    ] {
        let refused = open(&mut shell, bad);
        assert_eq!(refused.outcome, OperationOutcome::Rejected, "{bad:?}");
    }
    assert_eq!(tab_count(&shell), before);
    assert!(!engine
        .calls()
        .iter()
        .any(|call| call.starts_with("open-app ")));
}

#[test]
fn a_mode_page_hands_the_window_back_to_browse_then_the_essential_opens() {
    for page in [crate::BrowserPage::Mail, crate::BrowserPage::Calendar] {
        let (mut shell, engine, chrome, _screen) = setup_with_async_chrome();
        shell.handle(Command::Bootstrap);
        shell.handle_operation(Command::KeepSite("teams".into()));
        let teams = teams_tab(&shell).unwrap();
        shell.handle_operation(Command::ShowBrowserPage(Some(page)));
        assert_eq!(shell.active_browser_page(), Some(page));

        let opened = open(&mut shell, MEETING);

        assert_eq!(opened.outcome, OperationOutcome::Deferred, "{page:?}");
        assert!(matches!(
            shell.browser_after_return.as_deref(),
            Some(Command::OpenMeetingUrl(_))
        ));
        let (revision, _) = chrome.complete_browser_return(true);
        shell.browser_chrome_restored(revision, true);
        assert_eq!(shell.active_browser_page(), None, "{page:?}");
        assert_eq!(active(&shell), Some(teams), "{page:?}");
        assert!(heads_to(&engine, teams, MEETING), "{page:?}");
    }
}

#[test]
fn the_pure_helpers_classify_addresses_and_settings() {
    use super::super::kept_sites::{meeting_target, teams_app_link, TeamsJoinTarget};
    assert_eq!(
        TeamsJoinTarget::from_setting(None),
        TeamsJoinTarget::Essential
    );
    assert_eq!(
        TeamsJoinTarget::from_setting(Some("new_tab")),
        TeamsJoinTarget::NewTab
    );
    assert_eq!(
        TeamsJoinTarget::from_setting(Some("desktop_app")),
        TeamsJoinTarget::DesktopApp
    );
    assert_eq!(
        TeamsJoinTarget::from_setting(Some("")),
        TeamsJoinTarget::Essential
    );
    let url = meeting_target("https://teams.cloud.microsoft/meet/1?p=a#frag").unwrap();
    assert_eq!(
        teams_app_link(&url).as_deref(),
        Some("msteams://teams.cloud.microsoft/meet/1?p=a")
    );
    let other = meeting_target("https://meet.google.com/abc-defg-hij").unwrap();
    assert_eq!(teams_app_link(&other), None);
}
