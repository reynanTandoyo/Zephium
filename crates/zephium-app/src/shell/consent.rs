//! Fork (T-1486): when the cookie banner of a page is refused.
//!
//! The shell decides once for each loaded document, from the setting, the
//! switch of the site and the kind of tab, so a change of either works from
//! the next load on. The engine runs the script and answers with one outcome,
//! which is taken only for the document it was asked for. Only the count of
//! refused banners per day is stored (T-1487), none for a private window.

use std::collections::HashMap;

use zephium_core::item::TabContent;
use zephium_core::ports::engine::{CookieBannerOutcome, NavigationPresentationId};

use super::*;

const SETTING: &str = "blocker.cookie_banners";

/// Why the banner of a page is left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeftAlone {
    /// The person chose to only hide banners, or to leave them.
    Setting,
    /// Zephium's own page, or a page of an extension.
    OwnPage,
    /// No http or https address.
    NoWebAddress,
    /// Protection is off, for this site or for all.
    ProtectionOff,
}

/// Pages that Work drives are no tabs of the shell and never get here.
fn left_alone(
    setting: Option<&str>,
    content: TabContent,
    url: &url::Url,
    protection_on: bool,
) -> Option<LeftAlone> {
    if matches!(setting, Some("hide" | "off")) {
        Some(LeftAlone::Setting)
    } else if content != TabContent::Web {
        Some(LeftAlone::OwnPage)
    } else if !matches!(url.scheme(), "http" | "https") {
        Some(LeftAlone::NoWebAddress)
    } else if !protection_on {
        Some(LeftAlone::ProtectionOff)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    LeftAlone,
    Asked,
    Answered,
}

/// The document each tab shows and what was decided for it.
#[derive(Default)]
pub(super) struct ConsentState {
    pages: HashMap<ItemId, (NavigationPresentationId, Progress)>,
}

impl ConsentState {
    /// What was decided for exactly this document.
    fn progress(&self, id: ItemId, navigation: NavigationPresentationId) -> Option<Progress> {
        self.pages
            .get(&id)
            .filter(|(current, _)| *current == navigation)
            .map(|(_, progress)| *progress)
    }

    /// Takes the one answer a document may give; false for a late, second or
    /// unasked one.
    fn answer(&mut self, id: ItemId, navigation: NavigationPresentationId) -> bool {
        if self.progress(id, navigation) != Some(Progress::Asked) {
            return false;
        }
        self.pages.insert(id, (navigation, Progress::Answered));
        true
    }
}

impl Shell {
    /// `navigation` committed `url` in `id`, or finished loading it.
    pub(super) fn refuse_cookie_banner(
        &mut self,
        id: ItemId,
        navigation: NavigationPresentationId,
        url: &str,
    ) {
        let progress = match self.consent.progress(id, navigation) {
            Some(progress) => progress,
            None => {
                let Some((content, url)) = self.items.tab(id).and_then(|tab| {
                    let current = tab.url.as_ref().filter(|current| current.as_str() == url)?;
                    Some((tab.content, current.clone()))
                }) else {
                    // A newer address already took the place of this one.
                    return;
                };
                let protection_on = self
                    .profile_of_item(id)
                    .is_some_and(|profile| self.protection_on(profile, &url));
                let setting = self.store.app_setting(SETTING);
                let progress = match left_alone(setting.as_deref(), content, &url, protection_on) {
                    Some(_) => Progress::LeftAlone,
                    None => Progress::Asked,
                };
                let items = &self.items;
                self.consent.pages.retain(|id, _| items.tab(*id).is_some());
                self.consent.pages.insert(id, (navigation, progress));
                progress
            }
        };
        if progress == Progress::Asked {
            // Asked again when the page has loaded: the engine starts a
            // document once, and may have missed its first chance.
            self.engine.refuse_cookie_banner(id, navigation);
        }
    }

    /// The engine's one answer for a document.
    pub(super) fn on_cookie_banner(
        &mut self,
        id: ItemId,
        navigation: NavigationPresentationId,
        outcome: CookieBannerOutcome,
    ) {
        if self.consent.answer(id, navigation) {
            crate::diagnostic!("cookie banner: {}", outcome.name());
            if matches!(
                outcome,
                CookieBannerOutcome::Refused | CookieBannerOutcome::Essential
            ) {
                if let Some(profile) = self.profile_of_item(id) {
                    self.count_refused_banner(profile);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{setup_with_operation_log_and_failure, FakeStore};
    use super::*;
    use std::sync::atomic::Ordering;
    use zephium_core::item::BrowserOwnedTab;
    use zephium_core::ports::store::Store;

    const PAGE: &str = "https://www.example.com/";

    fn url(address: &str) -> url::Url {
        url::Url::parse(address).unwrap()
    }

    fn navigation(raw: u64) -> NavigationPresentationId {
        NavigationPresentationId::from_raw(raw)
    }

    fn started(store: Arc<FakeStore>) -> Shell {
        let (mut shell, ..) = setup_with_operation_log_and_failure(store, Box::new(|_| {}));
        shell.handle(Command::Bootstrap);
        shell
    }

    fn active(shell: &Shell) -> ItemId {
        shell.windows.focused().unwrap().active.unwrap()
    }

    /// Loads `address` in the tab in front as document `raw`.
    fn load(shell: &mut Shell, raw: u64, address: &str) -> ItemId {
        let id = active(shell);
        shell.handle(Command::Navigate {
            id,
            input: address.into(),
        });
        shell.handle(Command::Engine(EngineEvent::UrlChanged {
            id,
            url: address.into(),
        }));
        shell.handle(Command::Engine(EngineEvent::PresentationPending {
            id,
            navigation: navigation(raw),
            url: address.into(),
        }));
        id
    }

    fn report(shell: &mut Shell, id: ItemId, raw: u64) {
        shell.handle(Command::Engine(EngineEvent::CookieBanner {
            id,
            navigation: navigation(raw),
            outcome: CookieBannerOutcome::Refused,
        }));
    }

    #[test]
    fn every_reason_leaves_the_banner_alone() {
        let web = TabContent::Web;
        for setting in [None, Some("refuse"), Some("nonsense")] {
            assert_eq!(left_alone(setting, web, &url(PAGE), true), None);
        }
        assert_eq!(left_alone(None, web, &url("http://a.example/"), true), None);
        for setting in ["hide", "off"] {
            assert_eq!(
                left_alone(Some(setting), web, &url(PAGE), true),
                Some(LeftAlone::Setting)
            );
        }
        for content in [
            TabContent::ExtensionOwned,
            TabContent::BrowserOwned(BrowserOwnedTab::Settings),
        ] {
            assert_eq!(
                left_alone(None, content, &url(PAGE), true),
                Some(LeftAlone::OwnPage)
            );
        }
        for address in [
            "about:blank",
            "zephium://settings",
            "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/popup.html",
            "file:///C:/page.html",
        ] {
            assert_eq!(
                left_alone(None, web, &url(address), true),
                Some(LeftAlone::NoWebAddress),
                "{address}"
            );
        }
        assert_eq!(
            left_alone(None, web, &url(PAGE), false),
            Some(LeftAlone::ProtectionOff)
        );
    }

    #[test]
    fn a_document_is_asked_once_and_an_old_answer_is_dropped() {
        let mut shell = started(Arc::default());
        let id = load(&mut shell, 1, PAGE);
        assert_eq!(
            shell.consent.progress(id, navigation(1)),
            Some(Progress::Asked)
        );
        load(&mut shell, 2, "https://other.example/");
        report(&mut shell, id, 1);
        assert_eq!(shell.consent.progress(id, navigation(1)), None);
        assert_eq!(
            shell.consent.progress(id, navigation(2)),
            Some(Progress::Asked)
        );
        report(&mut shell, id, 2);
        assert_eq!(
            shell.consent.progress(id, navigation(2)),
            Some(Progress::Answered)
        );
        assert!(!shell.consent.answer(id, navigation(2)));
    }

    #[test]
    fn a_new_setting_works_from_the_next_load_on() {
        let store = Arc::new(FakeStore::default());
        let mut shell = started(store.clone());
        assert!(store.set_app_setting(SETTING.into(), "off".into()));
        let id = load(&mut shell, 1, PAGE);
        assert!(store.set_app_setting(SETTING.into(), "refuse".into()));
        shell.handle(Command::Engine(EngineEvent::PresentationReady {
            id,
            navigation: navigation(1),
            url: PAGE.into(),
        }));
        assert_eq!(
            shell.consent.progress(id, navigation(1)),
            Some(Progress::LeftAlone)
        );
        load(&mut shell, 2, PAGE);
        assert_eq!(
            shell.consent.progress(id, navigation(2)),
            Some(Progress::Asked)
        );
    }

    #[test]
    fn a_site_without_protection_keeps_its_banner() {
        let mut shell = started(Arc::default());
        let id = load(&mut shell, 1, PAGE);
        let profile = shell.profile_of_item(id).unwrap();
        assert!(shell.protection_on(profile, &url(PAGE)));
        let context = shell.focused_blocker_site_view().unwrap().context;
        shell.handle(Command::Engine(EngineEvent::LoadingChanged {
            id,
            loading: false,
        }));
        shell.handle(Command::Operation {
            operation_id: "pause".into(),
            command: Box::new(Command::ChangeBlockerSite {
                context: Box::new(context),
                action: zephium_ipc::BlockerSiteAction::Pause { paused: true },
            }),
        });
        assert!(!shell.protection_on(profile, &url(PAGE)));
        assert!(shell.protection_on(profile, &url("https://other.example/")));
        load(&mut shell, 2, PAGE);
        assert_eq!(
            shell.consent.progress(id, navigation(2)),
            Some(Progress::LeftAlone)
        );
    }

    #[test]
    fn a_private_window_refuses_and_stores_nothing() {
        let store = Arc::new(FakeStore::default());
        let mut shell = started(store.clone());
        let _ = shell.operation_enter_private();
        let before = store.statistics_writes.load(Ordering::Relaxed);
        let id = load(&mut shell, 1, PAGE);
        let profile = shell.profile_of_item(id).unwrap();
        assert!(shell.incognito_profile(profile));
        report(&mut shell, id, 1);
        assert_eq!(
            shell.consent.progress(id, navigation(1)),
            Some(Progress::Answered)
        );
        assert_eq!(store.statistics_writes.load(Ordering::Relaxed), before);
        assert!(!store.statistics.lock().unwrap().contains_key(&profile));
    }
}
