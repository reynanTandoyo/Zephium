//! Fork: the start page and own name of each Essential.

use std::collections::BTreeMap;

use zephium_core::ids::ItemId;
use zephium_core::item::Placement;

use super::kept_sites;
use super::Shell;
use super::*;

/// The app setting that holds every Essential's start page and own name.
pub(super) const ESSENTIAL_PAGES_SETTING: &str = "fork.essential_pages";
/// Most Essentials that keep a start page.
pub(super) const MAX_PAGES: usize = 256;
/// Longest start-page address accepted, before trimming.
const MAX_URL_BYTES: usize = 2048;
/// Longest own name, in characters.
const MAX_NAME_CHARS: usize = 80;
/// Largest text form the setting may take.
const MAX_SETTING_BYTES: usize = 60 * 1024;
/// What `sanitize_page_title` answers for text with no usable character.
const UNTITLED: &str = "Untitled";

/// One Essential's start page and the name the person gave it, if any.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct EssentialPage {
    pub(super) url: url::Url,
    pub(super) name: Option<String>,
}

/// Start pages and own names by Essential, keyed by the id's text form.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct EssentialPages {
    pages: BTreeMap<String, EssentialPage>,
}

/// The start page an Essential opens: an ordinary web address, bounded and
/// without credentials. Anything else is refused.
fn start_page(input: &str) -> Option<url::Url> {
    if input.len() > MAX_URL_BYTES {
        return None;
    }
    let url = zephium_core::navigation::external_target(input.trim())?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

/// The name the person gave an Essential: the title as the sanitizer keeps
/// it, trimmed and cut to `MAX_NAME_CHARS`. `None` when no name remains.
fn own_name(input: &str) -> Option<String> {
    let trimmed = input.trim();
    // The sanitizer answers `UNTITLED` for text with no usable character, so
    // a name is judged by its own characters, not by that fallback.
    let has_text = trimmed
        .chars()
        .any(|c| zephium_core::item::sanitize_page_title(&c.to_string()) != UNTITLED);
    if !has_text {
        return None;
    }
    let title = zephium_core::item::sanitize_page_title(trimmed);
    let name: String = title.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end();
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

impl EssentialPages {
    pub(super) fn get(&self, id: ItemId) -> Option<&EssentialPage> {
        self.pages.get(&id.to_string())
    }

    /// Sets the page of `id`. Returns `false`, and changes nothing, when that
    /// would add an entry past `MAX_PAGES` or make the text form pass
    /// `MAX_SETTING_BYTES`.
    pub(super) fn set(&mut self, id: ItemId, page: EssentialPage) -> bool {
        let key = id.to_string();
        if !self.pages.contains_key(&key) && self.pages.len() >= MAX_PAGES {
            return false;
        }
        let previous = self.pages.insert(key.clone(), page);
        if self.to_setting().len() <= MAX_SETTING_BYTES {
            return true;
        }
        match previous {
            Some(old) => {
                self.pages.insert(key, old);
            }
            None => {
                self.pages.remove(&key);
            }
        }
        false
    }

    pub(super) fn remove(&mut self, id: ItemId) -> Option<EssentialPage> {
        self.pages.remove(&id.to_string())
    }

    /// Keeps only the Essentials `keep` accepts. An entry whose key is not an
    /// id is dropped as well.
    pub(super) fn retain(&mut self, mut keep: impl FnMut(ItemId) -> bool) {
        self.pages
            .retain(|key, _| ItemId::parse(key).is_some_and(&mut keep));
    }

    /// The text the app setting holds: a JSON object from id to
    /// `{"url", "name"}`.
    pub(super) fn to_setting(&self) -> String {
        let object: serde_json::Map<String, serde_json::Value> = self
            .pages
            .iter()
            .map(|(key, page)| {
                let entry = serde_json::json!({ "url": page.url.as_str(), "name": page.name });
                (key.clone(), entry)
            })
            .collect();
        serde_json::Value::Object(object).to_string()
    }

    /// Reads the setting text. Never fails: text that is too long or is not a
    /// JSON object gives an empty list, and an entry without a valid id and
    /// start page is left out. A name goes through `own_name`.
    pub(super) fn from_setting(text: &str) -> Self {
        let mut pages = Self::default();
        if text.len() > MAX_SETTING_BYTES {
            return pages;
        }
        let Ok(serde_json::Value::Object(entries)) =
            serde_json::from_str::<serde_json::Value>(text)
        else {
            return pages;
        };
        for (key, entry) in entries {
            let Some(id) = ItemId::parse(&key) else {
                continue;
            };
            let Some(url) = entry
                .get("url")
                .and_then(serde_json::Value::as_str)
                .and_then(start_page)
            else {
                continue;
            };
            let name = entry
                .get("name")
                .and_then(serde_json::Value::as_str)
                .and_then(own_name);
            pages.set(id, EssentialPage { url, name });
        }
        pages
    }
}

impl Shell {
    /// Fork: remembers `url` as the start page of Essential `id`, with the name
    /// the person gave it. Nothing is remembered in a private window, for an
    /// item outside every profile, or for an address that is not a plain web
    /// address.
    pub(super) fn remember_essential(&mut self, id: ItemId, url: &url::Url, name: Option<String>) {
        let Some(profile) = self.profile_of_item(id) else {
            return;
        };
        if self.incognito_profile(profile) {
            return;
        }
        let Some(page) = start_page(url.as_str()) else {
            return;
        };
        let name = name.as_deref().and_then(own_name);
        let entry = EssentialPage { url: page, name };
        if self.essential_pages.set(id, entry) {
            self.save_essential_pages();
        }
    }

    /// Fork: forgets the start page of Essential `id`, and saves the list when
    /// it had one.
    pub(super) fn forget_essential(&mut self, id: ItemId) {
        if self.essential_pages.remove(id).is_some() {
            self.save_essential_pages();
        }
    }

    /// Fork: an Essential made from a tab keeps the address that tab has now.
    /// One already kept keeps its first address, so a reorder changes nothing.
    pub(super) fn remember_tab_essential(&mut self, id: ItemId) {
        if self.essential_pages.get(id).is_some() {
            return;
        }
        if let Some(url) = self.items.tab(id).and_then(|tab| tab.url.clone()) {
            self.remember_essential(id, &url, None);
        }
    }

    /// Fork: the start page of Essential `id`: the address it was made with,
    /// else the address of its tab.
    pub(super) fn start_page_of(&self, id: ItemId) -> Option<url::Url> {
        self.essential_pages
            .get(id)
            .map(|page| page.url.clone())
            .or_else(|| self.items.tab(id)?.url.clone())
    }

    /// Fork (T-1300): changes the own name and start page of Essential `id`
    /// of the focused space, with the same checks as keep-alive. A closed
    /// Essential opens the new address next time; a running one is not
    /// navigated and keeps its page until it closes. Nothing changes for an
    /// address that is not a plain web address, a list that is full, or the
    /// same name and address as now.
    pub(super) fn operation_edit_essential(
        &mut self,
        id: ItemId,
        name: &str,
        url: &str,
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
        let Some(start) = start_page(url) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let page = EssentialPage {
            url: start.clone(),
            name: own_name(name),
        };
        if self.essential_pages.get(id) == Some(&page) {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        let own = page.name.clone();
        let previous = self.essential_pages.get(id).cloned();
        if !self.essential_pages.set(id, page) {
            return operation_result(
                OperationOutcome::Rejected,
                OperationReason::ItemLimitReached,
            );
        }
        let closed = self.items.tab(id).is_some_and(|tab| !tab.has_view());
        // Read before the address moves: the title a closed Essential keeps is
        // judged by its old address and title.
        let shown = self.items.tab(id).and_then(|tab| tab.url.clone());
        let shown_title = self
            .items
            .tab(id)
            .map(|tab| tab.title.clone())
            .unwrap_or_default();
        // The old own name is not the old page's title: it must not stay as one.
        let old_name = previous.as_ref().and_then(|old| old.name.as_deref());
        let shown_title = if old_name == Some(shown_title.as_str()) {
            String::new()
        } else {
            shown_title
        };
        if closed && !self.items.set_unloaded_url(id, start.clone()) {
            // Put the saved list back as it was: nothing changed.
            match previous {
                Some(old) => {
                    let _ = self.essential_pages.set(id, old);
                }
                None => {
                    let _ = self.essential_pages.remove(id);
                }
            }
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        }
        if closed {
            let title = kept_title(own.as_deref(), &start, shown.as_ref(), &shown_title);
            self.items.set_title(id, title);
        }
        self.save_essential_pages();
        mutation_result(self.commit(Vec::new()))
    }

    /// Fork (T-1300): keeps `url` as a new Essential of the focused space,
    /// titled by its host and unloaded until it is opened. A private window
    /// adds nothing, and an address already kept is not kept again.
    pub(super) fn operation_add_essential(&mut self, url: &str) -> OperationDisposition {
        let Some((profile, space)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space))
        else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        if self.incognito_profile(profile) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        let Some(start) = start_page(url) else {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidInput);
        };
        let title = start.host_str().unwrap_or_default().to_owned();
        let site = crate::ImportedSite {
            url: start.to_string(),
            title,
        };
        if self.keep_imported_sites(space, vec![site]) == 0 {
            return operation_result(OperationOutcome::NoOp, OperationReason::StateUnchanged);
        }
        operation_result(OperationOutcome::Applied, OperationReason::MutationApplied)
    }

    /// Fork (T-1311): at bootstrap, gives every Essential of a regular profile
    /// its start page before any view exists. An entry whose Essential is gone
    /// is dropped; an Essential with no entry gets one, at the catalog address
    /// its host names, else at the address it has now. Each Essential then
    /// shows its start page, unloaded. The list is saved only when it changed.
    pub(super) fn apply_essential_pages(&mut self) {
        let stored = self
            .store
            .app_setting(ESSENTIAL_PAGES_SETTING)
            .unwrap_or_default();
        let loaded = EssentialPages::from_setting(&stored);
        let mut pages = loaded.clone();
        let essentials = self.regular_essentials();

        let before = pages.pages.len();
        pages.retain(|id| essentials.contains(&id));
        let dropped = before - pages.pages.len();

        let mut repaired = 0;
        for id in &essentials {
            if pages.get(*id).is_some() {
                continue;
            }
            let Some(present) = self.items.tab(*id).and_then(|tab| tab.url.clone()) else {
                continue;
            };
            let address = catalog_address(&present).unwrap_or(present);
            let Some(url) = start_page(address.as_str()) else {
                continue;
            };
            if pages.set(*id, EssentialPage { url, name: None }) {
                repaired += 1;
            }
        }

        let mut applied = 0;
        for id in &essentials {
            let Some(page) = pages.get(*id).cloned() else {
                continue;
            };
            let Some(tab) = self.items.tab(*id) else {
                continue;
            };
            let shown = tab.url.clone();
            let shown_title = tab.title.clone();
            if !self.items.set_unloaded_url(*id, page.url.clone()) {
                continue;
            }
            applied += 1;
            if shown.as_ref() != Some(&page.url) {
                let title = kept_title(
                    page.name.as_deref(),
                    &page.url,
                    shown.as_ref(),
                    &shown_title,
                );
                self.items.set_title(*id, title);
            }
        }

        let changed = pages != loaded;
        self.essential_pages = pages;
        if changed {
            self.save_essential_pages();
        }
        crate::diagnostic!(
            "essentials: start pages applied={applied} repaired={repaired} dropped={dropped}"
        );
    }

    /// Every web tab kept in Favorites of a space that is not a private
    /// window's: the Essentials that may keep a start page.
    fn regular_essentials(&self) -> Vec<ItemId> {
        let mut found = Vec::new();
        for space in self.spaces.iter() {
            if self.incognito_profile(space.profile) {
                continue;
            }
            for id in self.items.roots(Placement::Favorites { space: space.id }) {
                let web = self
                    .items
                    .tab(*id)
                    .is_some_and(|tab| tab.content == zephium_core::item::TabContent::Web);
                if web {
                    found.push(*id);
                }
            }
        }
        found
    }

    fn save_essential_pages(&mut self) {
        let _ = self.store.set_app_setting(
            ESSENTIAL_PAGES_SETTING.into(),
            self.essential_pages.to_setting(),
        );
    }
}

/// The catalog address of the site `address` belongs to: the one whose host,
/// without a leading `www.`, equals the address's host without it.
fn catalog_address(address: &url::Url) -> Option<url::Url> {
    let host = bare_host(address.host_str()?);
    kept_sites::KEPT_SITES.iter().find_map(|site| {
        let catalog = url::Url::parse(site.url).ok()?;
        (bare_host(catalog.host_str()?) == host).then_some(catalog)
    })
}

fn bare_host(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// The title a closed Essential is kept under: the name the person gave it;
/// else the title of its tab while the tab is on its start page; else the
/// catalog title of that address; else its host.
pub(super) fn kept_title(
    name: Option<&str>,
    start: &url::Url,
    shown: Option<&url::Url>,
    tab_title: &str,
) -> String {
    if let Some(name) = name {
        return name.to_owned();
    }
    if shown == Some(start) && !tab_title.is_empty() {
        return tab_title.to_owned();
    }
    if let Some(site) = kept_sites::KEPT_SITES
        .iter()
        .find(|site| url::Url::parse(site.url).ok().as_ref() == Some(start))
    {
        return site.title.to_owned();
    }
    start.host_str().unwrap_or(start.as_str()).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str, name: Option<&str>) -> EssentialPage {
        EssentialPage {
            url: start_page(url).expect("a valid start page"),
            name: name.map(str::to_owned),
        }
    }

    /// Setting text for `entries`, built the way the app setting is.
    fn setting(entries: Vec<(String, serde_json::Value)>) -> String {
        let object: serde_json::Map<String, serde_json::Value> = entries.into_iter().collect();
        serde_json::Value::Object(object).to_string()
    }

    #[test]
    fn the_setting_has_its_name() {
        assert_eq!(ESSENTIAL_PAGES_SETTING, "fork.essential_pages");
    }

    #[test]
    fn a_saved_list_reads_back_unchanged() {
        let (first, second) = (ItemId::generate(), ItemId::generate());
        let mut pages = EssentialPages::default();
        assert!(pages.set(first, page("https://www.youtube.com/", Some("YouTube"))));
        assert!(pages.set(second, page("https://claude.ai/", None)));
        let restored = EssentialPages::from_setting(&pages.to_setting());
        assert_eq!(restored, pages);
        assert_eq!(
            restored.get(first),
            Some(&page("https://www.youtube.com/", Some("YouTube")))
        );
        assert_eq!(
            restored.get(second).and_then(|page| page.name.as_deref()),
            None
        );
    }

    #[test]
    fn broken_text_gives_an_empty_list() {
        for text in ["", "not json", "[]", "\"text\"", "null", "{\"id\":"] {
            assert_eq!(
                EssentialPages::from_setting(text),
                EssentialPages::default(),
                "{text}"
            );
        }
        let padded = format!("{{\"pad\": \"{}\"}}", "x".repeat(MAX_SETTING_BYTES));
        assert_eq!(
            EssentialPages::from_setting(&padded),
            EssentialPages::default()
        );
    }

    #[test]
    fn foreign_and_refused_entries_are_left_out() {
        let kept = ItemId::generate();
        let text = setting(vec![
            (
                kept.to_string(),
                serde_json::json!({"url": "https://claude.ai/", "name": "Claude"}),
            ),
            (
                "not-an-id".into(),
                serde_json::json!({"url": "https://example.com/"}),
            ),
            (
                ItemId::generate().to_string(),
                serde_json::json!({"url": "javascript:alert(1)"}),
            ),
            (
                ItemId::generate().to_string(),
                serde_json::json!({"url": "file:///C:/Users/secret.txt"}),
            ),
            (
                ItemId::generate().to_string(),
                serde_json::json!({"url": "https://user:pass@example.com/"}),
            ),
            (
                ItemId::generate().to_string(),
                serde_json::json!("https://example.com/"),
            ),
            (
                ItemId::generate().to_string(),
                serde_json::json!({"name": "No address"}),
            ),
        ]);
        let loaded = EssentialPages::from_setting(&text);
        assert_eq!(loaded.pages.len(), 1);
        assert_eq!(
            loaded.get(kept).and_then(|page| page.name.as_deref()),
            Some("Claude")
        );
    }

    #[test]
    fn only_plain_web_addresses_are_start_pages() {
        for input in [
            "",
            "javascript:alert(1)",
            "file:///C:/Users/reyna/secret.txt",
            "https://user:pass@example.com/",
            "https://user@example.com/",
            "about:blank",
            "zephium://settings",
        ] {
            assert!(start_page(input).is_none(), "{input}");
        }
        let too_long = format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES));
        assert!(start_page(&too_long).is_none());
        assert_eq!(
            start_page(" https://www.youtube.com/ ").map(|url| url.to_string()),
            Some("https://www.youtube.com/".into())
        );
    }

    #[test]
    fn own_names_are_trimmed_bounded_and_never_empty() {
        assert_eq!(own_name("  YouTube  "), Some("YouTube".into()));
        assert_eq!(own_name("Untitled"), Some("Untitled".into()));
        assert_eq!(own_name(""), None);
        assert_eq!(own_name("   "), None);
        assert_eq!(own_name("\u{202e}\u{7}"), None);
        let long = own_name(&"x".repeat(MAX_NAME_CHARS + 5));
        assert_eq!(long.map(|name| name.chars().count()), Some(MAX_NAME_CHARS));
    }

    #[test]
    fn an_empty_name_loads_as_no_name() {
        let id = ItemId::generate();
        let text = setting(vec![(
            id.to_string(),
            serde_json::json!({"url": "https://claude.ai/", "name": "   "}),
        )]);
        let loaded = EssentialPages::from_setting(&text);
        assert_eq!(loaded.get(id).map(|page| page.name.clone()), Some(None));
    }

    #[test]
    fn at_most_256_entries_are_kept() {
        let ids: Vec<ItemId> = (0..MAX_PAGES).map(|_| ItemId::generate()).collect();
        let mut pages = EssentialPages::default();
        for (index, id) in ids.iter().enumerate() {
            assert!(pages.set(*id, page(&format!("https://site{index}.example/"), None)));
        }
        let before = pages.clone();
        assert!(!pages.set(ItemId::generate(), page("https://claude.ai/", None)));
        assert_eq!(pages, before);
        // A page already kept may still change at the limit.
        assert!(pages.set(ids[0], page("https://claude.ai/", Some("Claude"))));
        assert_eq!(pages.pages.len(), MAX_PAGES);
    }

    #[test]
    fn the_text_form_stays_within_its_size_limit() {
        let long = format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES - 20));
        let name = "n".repeat(MAX_NAME_CHARS);
        let mut pages = EssentialPages::default();
        while pages.set(ItemId::generate(), page(&long, Some(&name))) {}
        assert!(!pages.pages.is_empty() && pages.pages.len() < MAX_PAGES);
        let before = pages.clone();
        assert!(!pages.set(ItemId::generate(), page(&long, Some(&name))));
        assert_eq!(pages, before);
        assert!(pages.to_setting().len() <= MAX_SETTING_BYTES);
    }

    #[test]
    fn remove_and_retain_drop_the_chosen_entries() {
        let (keep, drop) = (ItemId::generate(), ItemId::generate());
        let mut pages = EssentialPages::default();
        assert!(pages.set(keep, page("https://claude.ai/", None)));
        assert!(pages.set(drop, page("https://github.com/", Some("GitHub"))));
        assert_eq!(
            pages.remove(drop).and_then(|page| page.name),
            Some("GitHub".into())
        );
        assert!(pages.remove(drop).is_none());
        assert!(pages.set(drop, page("https://github.com/", None)));
        pages.retain(|id| id == keep);
        assert!(pages.get(keep).is_some());
        assert!(pages.get(drop).is_none());
    }
}
