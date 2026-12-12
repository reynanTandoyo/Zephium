//! Fork (T-778): a tab that shows an extension's own page (`chrome-extension://<id>/…`, such
//! as a password manager's popout opened as a tab, T-650) wears the extension's toolbar icon
//! and its address field reads `chrome-extension://<name>`, never the extension's 32-letter id.
//! The scheme always stays in front, so an extension named like a site cannot pass for one.
//!
//! The icon is the exact 32x32 RGBA raster the toolbar already shows for the extension, so it
//! travels the ordinary favicon path (cache, `IconRef`, `Favicons` projection): chrome is never
//! given an image address or an image format to decode. It is held for the session only and
//! never written to the profile's favicon store.

use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::item::TabState;
use zephium_core::navigation::extension_document_id;

use super::Shell;

/// The most characters of an extension's name the address field is given.
const MAX_ADDRESS_NAME_CHARS: usize = 64;

/// The favicon key every page of one extension shares: its scheme and id, with no path. It can
/// equal no web origin (`http`/`https` only) and no page key (those carry a path).
pub(super) fn extension_icon_key(url: &url::Url) -> Option<String> {
    extension_document_id(url).map(|id| format!("chrome-extension://{id}"))
}

impl Shell {
    /// The name the address field shows, behind `chrome-extension://`, for the extension page
    /// `tab` (item `id`) in place of its id: the running extension's name, made fit to stand
    /// where an address does. `None` for any other page, and while the extension is not running.
    pub(super) fn extension_address_name(&self, id: ItemId, tab: &TabState) -> Option<String> {
        let url = tab.url.as_ref()?;
        address_name(&self.extension_page_name(id, url)?)
    }

    /// The raster the profile's toolbar shows for the extension with this Chrome id, from the
    /// latest action snapshot.
    fn extension_toolbar_icon(&self, profile: ProfileId, extension: &str) -> Option<&[u8]> {
        let install = self.web_extension_install(profile, extension)?;
        self.extension_actions
            .snapshot(profile)?
            .actions()
            .iter()
            .find(|action| action.runtime().install_id() == install)?
            .icon()
            .map(|icon| icon.rgba())
    }

    /// Caches the toolbar icon of the extension whose page `id` shows under that extension's
    /// favicon key. True when the cache now holds a raster it did not hold before.
    pub(super) fn adopt_extension_page_icon(&mut self, id: ItemId) -> bool {
        let Some(profile) = self.profile_of_item(id) else {
            return false;
        };
        let Some(url) = self.items.tab(id).and_then(|tab| tab.url.as_ref()) else {
            return false;
        };
        let (Some(extension), Some(key)) = (extension_document_id(url), extension_icon_key(url))
        else {
            return false;
        };
        let Some(rgba) = self
            .extension_toolbar_icon(profile, extension)
            .and_then(zephium_core::icon::validated_rgba32)
            .map(<[u8]>::to_vec)
        else {
            return false;
        };
        let key = (profile, key);
        let revision = zephium_core::icon::revision(&rgba);
        if revision.is_some()
            && self
                .favicons
                .icon_values
                .get(&key)
                .map(|record| &record.revision)
                == revision.as_ref()
        {
            return false;
        }
        self.cache_icon(key, &rgba)
    }

    /// After the profile's toolbar actions change, every open page of an extension takes its
    /// extension's current icon; the tab list is projected again when one changed.
    pub(super) fn adopt_extension_page_icons(&mut self, profile: ProfileId) {
        let pages: Vec<ItemId> = self
            .items
            .view_ids()
            .into_iter()
            .filter(|id| {
                self.profile_of_item(*id) == Some(profile)
                    && self
                        .items
                        .tab(*id)
                        .and_then(|tab| tab.url.as_ref())
                        .is_some_and(|url| extension_document_id(url).is_some())
            })
            .collect();
        let mut changed = false;
        for id in pages {
            changed |= self.adopt_extension_page_icon(id);
        }
        if changed {
            self.project_items();
        }
    }
}

/// An extension's name as the address field may show it: without control, direction-override
/// or invisible characters (which could make it read as some other address), trimmed and
/// bounded. `None` when nothing visible is left.
fn address_name(name: &str) -> Option<String> {
    let shown: String = name
        .chars()
        .filter(|character| !character.is_control() && !invisible(*character))
        .take(MAX_ADDRESS_NAME_CHARS)
        .collect();
    let shown = shown.trim();
    (!shown.is_empty()).then(|| shown.to_owned())
}

/// Bidirectional marks, embeddings, overrides and isolates, and zero-width characters.
fn invisible(character: char) -> bool {
    matches!(
        character,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::{address_name, extension_icon_key, MAX_ADDRESS_NAME_CHARS};

    #[test]
    fn an_extension_page_is_keyed_by_its_extension_alone() {
        let key = |address: &str| extension_icon_key(&url::Url::parse(address).unwrap());
        let expected = Some("chrome-extension://nngceckbapebfimnlniiiahkandclblb".to_owned());
        assert_eq!(
            key("chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html#/login"),
            expected
        );
        assert_eq!(
            key("chrome-extension://nngceckbapebfimnlniiiahkandclblb/"),
            expected
        );
        // The key names no page, so the cache treats it as an origin.
        assert!(!zephium_core::icon::names_page(
            expected.as_deref().unwrap()
        ));
        for other in [
            "https://nngceckbapebfimnlniiiahkandclblb.com/",
            "chrome-extension://not-an-extension-id/page.html",
            "chrome-extension://NNGCECKBAPEBFIMNLNIIIAHKANDCLBLB/page.html",
            "chrome-extension://user@nngceckbapebfimnlniiiahkandclblb/page.html",
            "chrome-extension://nngceckbapebfimnlniiiahkandclblb:8080/page.html",
            "about:blank",
        ] {
            assert_eq!(key(other), None, "{other}");
        }
    }

    #[test]
    fn a_name_is_shown_as_it_reads() {
        assert_eq!(address_name("Bitwarden").as_deref(), Some("Bitwarden"));
        assert_eq!(
            address_name("  Bitwarden Password Manager ").as_deref(),
            Some("Bitwarden Password Manager")
        );
        assert_eq!(
            address_name("1Password – Mot de passe").as_deref(),
            Some("1Password – Mot de passe")
        );
    }

    #[test]
    fn a_name_cannot_turn_itself_around_or_hide_in_the_field() {
        // A right-to-left override would make "moc.elgoog" read as an address.
        assert_eq!(
            address_name("\u{202E}moc.elgoog\u{202C}").as_deref(),
            Some("moc.elgoog")
        );
        assert_eq!(
            address_name("Bit\u{200B}war\u{2066}den\u{2069}\u{FEFF}").as_deref(),
            Some("Bitwarden")
        );
        assert_eq!(
            address_name("Vault\nUnlock\t").as_deref(),
            Some("VaultUnlock")
        );
        for nothing in ["", "   ", "\u{202E}\u{202C}", "\u{200B}\u{200D}", "\n\r\t"] {
            assert_eq!(address_name(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn a_long_name_is_bounded() {
        let long = "é".repeat(MAX_ADDRESS_NAME_CHARS * 4);
        let shown = address_name(&long).unwrap();
        assert_eq!(shown.chars().count(), MAX_ADDRESS_NAME_CHARS);
    }
}
