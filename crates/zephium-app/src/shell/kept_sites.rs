//! The sites onboarding offers to keep. Chrome names a site by its catalog id
//! and never supplies a URL or pixels: both are fixed here, and each mark is
//! the exact raster the favicon store accepts, so seeding one decodes nothing.
use super::*;

/// Essentials taken from another browser at once; a row, not a library.
const MAX_IMPORTED_ESSENTIALS: usize = 64;

pub(super) struct KeptSite {
    pub(super) id: &'static str,
    pub(super) title: &'static str,
    pub(super) url: &'static str,
    pub(super) mark: &'static [u8; zephium_core::icon::RGBA32_BYTES],
}

macro_rules! site {
    ($id:literal, $title:literal, $url:literal) => {
        KeptSite {
            id: $id,
            title: $title,
            url: $url,
            mark: include_bytes!(concat!("../../../../assets/kept-sites/", $id, ".rgba")),
        }
    };
}

pub(super) const KEPT_SITES: &[KeptSite] = &[
    site!("slack", "Slack", "https://app.slack.com/client"),
    site!("notion", "Notion", "https://www.notion.so/"),
    site!("linear", "Linear", "https://linear.app/"),
    site!("github", "GitHub", "https://github.com/"),
    site!("figma", "Figma", "https://www.figma.com/files"),
    site!("chatgpt", "ChatGPT", "https://chatgpt.com/"),
    site!("claude", "Claude", "https://claude.ai/"),
    // Fork: Gemini joins the catalog.
    site!("gemini", "Gemini", "https://gemini.google.com/app"),
    site!("youtube", "YouTube", "https://www.youtube.com/"),
    site!("spotify", "Spotify", "https://open.spotify.com/"),
    site!("whatsapp", "WhatsApp", "https://web.whatsapp.com/"),
    // Fork: Microsoft Teams joins the catalog.
    site!("teams", "Teams", "https://teams.microsoft.com/"),
];

/// Fork: the catalog sites kept once per install, in dock order, when the
/// focused space has no Essentials yet. The person can let any of them go,
/// and they are not kept again: the app setting below records the one time.
/// Onboarding pre-selects the same list (`DEFAULT_ESSENTIALS` in
/// `frame/src/features/onboarding/lib/catalog.ts`); keep the two equal.
pub(super) const DEFAULT_ESSENTIALS: &[&str] = &[
    "whatsapp", "github", "youtube", "claude", "gemini", "spotify", "teams",
];
const DEFAULT_ESSENTIALS_SETTING: &str = "fork.default_essentials";

pub(super) fn kept_site(id: &str) -> Option<&'static KeptSite> {
    KEPT_SITES.iter().find(|site| site.id == id)
}

impl Shell {
    /// Keeps [`DEFAULT_ESSENTIALS`] in the focused space once per install, if
    /// that space has no Essentials. Recorded whether or not anything was
    /// kept, so Essentials the person lets go never come back on their own.
    pub(super) fn seed_default_essentials(&mut self) {
        if self.store.app_setting(DEFAULT_ESSENTIALS_SETTING).is_some() {
            return;
        }
        let Some(space) = self.windows.focused().map(|window| window.space) else {
            return;
        };
        if self.items.roots(Placement::Favorites { space }).is_empty() {
            for id in DEFAULT_ESSENTIALS {
                let _ = self.operation_keep_site(id);
            }
        }
        let _ = self
            .store
            .set_app_setting(DEFAULT_ESSENTIALS_SETTING.into(), "done".into());
    }

    /// Keeps one catalog site in the focused space's Essentials, unloaded,
    /// with its mark already in place. A site already kept is left as it is,
    /// so a repeated request cannot stack duplicates.
    pub(super) fn operation_keep_site(&mut self, id: &str) -> OperationDisposition {
        let Some(site) = kept_site(id) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let Some((profile, space)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space))
        else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        let Ok(url) = url::Url::parse(site.url) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let placement = Placement::Favorites { space };
        let kept = self.items.roots(placement).iter().any(|existing| {
            self.items
                .tab(*existing)
                .and_then(|tab| tab.url.as_ref())
                .is_some_and(|existing| existing == &url)
        });
        if kept {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        let inserted = (0..8).any(|_| {
            self.items
                .insert_unloaded_tab(ItemId::generate(), placement, url.clone(), site.title)
        });
        if !inserted {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        self.seed_kept_site_mark(profile, &url, site.mark);
        mutation_result(self.commit(Vec::new()))
    }

    /// Lets go of a catalog site kept and never opened: it leaves the
    /// Essentials whole, where closing an Essential would put it back. One
    /// that has been opened is the sidebar's to manage, not onboarding's.
    pub(super) fn operation_release_site(&mut self, id: &str) -> OperationDisposition {
        let Some(site) = kept_site(id) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let Some(space) = self.windows.focused().map(|window| window.space) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        let Ok(url) = url::Url::parse(site.url) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let placement = Placement::Favorites { space };
        let Some(kept) = self
            .items
            .roots(placement)
            .iter()
            .copied()
            .find(|existing| {
                self.items
                    .tab(*existing)
                    .and_then(|tab| tab.url.as_ref())
                    .is_some_and(|existing| existing == &url)
            })
        else {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        };
        if self.items.tab(kept).is_none_or(|tab| tab.has_view()) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        self.cancel_favicon_attempt(kept);
        self.new_tab_destinations.remove(&kept);
        let fx = self.items.remove(kept);
        mutation_result(self.commit(fx))
    }

    /// Keeps sites another browser kept in `space`, after those already kept
    /// and without repeating one. They wait unloaded, as kept sites do until
    /// opened.
    pub(super) fn keep_imported_sites(
        &mut self,
        space: SpaceId,
        sites: Vec<crate::ImportedSite>,
    ) -> u32 {
        let placement = Placement::Favorites { space };
        let mut kept: std::collections::HashSet<url::Url> = self
            .items
            .roots(placement)
            .iter()
            .filter_map(|existing| self.items.tab(*existing)?.url.clone())
            .collect();
        let mut added = 0;
        for site in sites.into_iter().take(MAX_IMPORTED_ESSENTIALS) {
            let Some(url) = zephium_core::navigation::external_target(&site.url) else {
                continue;
            };
            if !kept.insert(url.clone()) {
                continue;
            }
            let title = zephium_core::item::sanitize_page_title(&site.title);
            if (0..8).any(|_| {
                self.items
                    .insert_unloaded_tab(ItemId::generate(), placement, url.clone(), &title)
            }) {
                added += 1;
            }
        }
        if added > 0 {
            let _ = self.commit(Vec::new());
        }
        added
    }

    /// The mark stands in until the site is opened and supplies its own. An
    /// icon already cached for the origin came from the site and is kept.
    fn seed_kept_site_mark(&mut self, profile: ProfileId, url: &url::Url, mark: &[u8]) {
        let Some(origin) = origin_of(url) else {
            return;
        };
        let key = (profile, origin.clone());
        if self.favicons.icon_values.contains_key(&key) || !self.cache_icon(key.clone(), mark) {
            return;
        }
        self.favicons.icons_checked.insert(key);
        if !self.incognito_profile(profile) {
            self.store.save_favicon(
                profile,
                origin,
                Some(zephium_core::icon::RGBA32_MIME.to_owned()),
                mark.to_vec(),
            );
        }
    }

    /// Fork: the host a kept-running Essential is recorded by, the same form
    /// the `essentials.keep_alive` setting holds.
    fn keep_alive_host(&self, id: ItemId) -> Option<String> {
        let url = self.items.tab(id)?.url.as_ref()?;
        zephium_core::time::normalize_site(url.as_str())
    }

    /// Fork: whether `id` is an Essential of a regular profile that the
    /// person asked to keep running. Such a page is never put to sleep or
    /// discarded, whatever the memory setting says.
    pub(super) fn keep_alive_essential(&self, id: ItemId) -> bool {
        if self.residency.keep_alive.is_empty() {
            return false;
        }
        if !matches!(
            self.items.get(id).map(|item| item.placement),
            Some(Placement::Favorites { .. })
        ) {
            return false;
        }
        if self
            .profile_of_item(id)
            .is_none_or(|profile| self.incognito_profile(profile))
        {
            return false;
        }
        self.keep_alive_host(id)
            .is_some_and(|host| self.residency.keep_alive.contains(&host))
    }

    /// Fork: once per launch, loads the kept-running Essentials of the focused
    /// regular space in the background, so a call or chat can reach the
    /// person before they have clicked the tile. Nothing is focused or
    /// selected, and a private window, memory pressure or a full view budget
    /// loads nothing. Decided once: an Essential the person closes later is
    /// not loaded again until they click it or Zephium restarts, and a chrome
    /// reload does not repeat it. Returns how many were loaded.
    pub(super) fn preload_keep_alive_essentials(&mut self) -> usize {
        if self.residency.keep_alive_preloaded {
            return 0;
        }
        let Some((profile, space)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space))
        else {
            return 0;
        };
        if self.incognito_profile(profile) {
            return 0;
        }
        self.residency.keep_alive_preloaded = true;
        if self.residency.keep_alive.is_empty() || !self.residency.memory_is_normal() {
            return 0;
        }
        let mut live = self.items.view_ids().len();
        let mut effects = Vec::new();
        let mut loaded = 0;
        for id in self.items.roots(Placement::Favorites { space }).to_vec() {
            if live >= self.residency.live_view_pressure_limit
                || !self.keep_alive_essential(id)
                || self.items.tab(id).is_none_or(|tab| {
                    tab.has_view() || tab.content != zephium_core::item::TabContent::Web
                })
            {
                continue;
            }
            let created = self.items.ensure_view(id);
            if !created.is_empty() {
                effects.extend(created);
                live += 1;
                loaded += 1;
            }
        }
        if loaded > 0 {
            let _ = self.commit(effects);
        }
        loaded
    }

    /// Fork: a kept-running Essential asks for the person's attention (a
    /// clicked call or chat notification). Its tab comes forward and Mail,
    /// Calendar or Work step back to Browse. Only a marked Essential may ask.
    pub(super) fn operation_activate_keep_alive_essential(
        &mut self,
        id: ItemId,
    ) -> OperationDisposition {
        if !self.keep_alive_essential(id) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        self.operation_activate(id)
    }

    /// Fork: marks or unmarks one Essential of the focused space as kept
    /// running in the background. At most `MAX_KEEP_ALIVE_ESSENTIALS` sites
    /// are kept; a fifth is refused with `ItemLimitReached` and nothing
    /// changes. The list is the `essentials.keep_alive` app setting, so it is
    /// saved and restored like any other.
    pub(super) fn operation_set_essential_keep_alive(
        &mut self,
        id: ItemId,
        keep: bool,
    ) -> OperationDisposition {
        let Some((profile, space)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space))
        else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        if !self.item_in_scope(id, profile, space) || self.incognito_profile(profile) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        if self.items.get(id).map(|item| item.placement) != Some(Placement::Favorites { space }) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        let Some(host) = self.keep_alive_host(id) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let mut sites = self.residency.keep_alive.clone();
        let listed = sites.contains(&host);
        if listed == keep {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        if keep {
            if sites.len() >= zephium_core::preferences::MAX_KEEP_ALIVE_ESSENTIALS {
                return operation_result(
                    OperationOutcome::Rejected,
                    OperationReason::ItemLimitReached,
                );
            }
            sites.push(host);
        } else {
            sites.retain(|site| *site != host);
        }
        self.operation_set_app_setting("essentials.keep_alive".into(), sites.join("\n"))
    }

    /// Names the focused profile, which is who the browser greets.
    pub(super) fn operation_rename_focused_profile(&mut self, name: &str) -> OperationDisposition {
        let Some(profile) = self.windows.focused().map(|window| window.profile) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        if !self.profiles.rename(profile, name) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        self.project_items();
        self.schedule_persist();
        operation_result(OperationOutcome::Applied, OperationReason::MutationApplied)
    }
}
