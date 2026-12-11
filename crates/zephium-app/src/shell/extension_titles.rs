//! Fork (T-763): a tab that shows an extension's own page (`chrome-extension://<id>/…`, such
//! as a password manager's unlock or passkey popout opened as a tab, T-650) is named by the
//! page's title, or by the extension's name while the page has none. Never by the extension's
//! 32-letter id, which is what the address-derived stand-in title would otherwise be.

use zephium_core::ids::ItemId;
use zephium_core::navigation::extension_document_id;

use super::Shell;

impl Shell {
    /// The name of the running extension whose page `url` is, in the profile that owns `id`.
    pub(super) fn extension_page_name(&self, id: ItemId, url: &url::Url) -> Option<String> {
        let extension = extension_document_id(url)?;
        let profile = self.profile_of_item(id)?;
        self.web_extension_name(profile, extension)
            .map(str::to_owned)
    }

    /// The title to keep for `id` when its page reports `title`: the page's own title, unless
    /// it is only a stand-in for a missing one on an extension's page, which the extension's
    /// name replaces.
    pub(super) fn extension_page_title(&self, id: ItemId, title: String) -> String {
        let Some(url) = self.items.tab(id).and_then(|tab| tab.url.as_ref()) else {
            return title;
        };
        let Some(extension) = extension_document_id(url) else {
            return title;
        };
        if !stands_in_for_title(&title, extension) {
            return title;
        }
        self.extension_page_name(id, url).unwrap_or(title)
    }
}

/// A title that is no title: empty, the engine's `Untitled`, or the page's address (whole,
/// without its scheme, or its bare id) reported in place of a missing one. No real title of
/// an extension's page carries the extension's own id.
fn stands_in_for_title(title: &str, extension: &str) -> bool {
    let title = title.trim();
    title.is_empty() || title == "Untitled" || title.to_ascii_lowercase().contains(extension)
}

#[cfg(test)]
mod tests {
    use super::stands_in_for_title;

    const ID: &str = "nngceckbapebfimnlniiiahkandclblb";

    #[test]
    fn a_missing_title_or_the_address_stands_in() {
        for title in [
            "",
            "   ",
            "Untitled",
            ID,
            "NNGCECKBAPEBFIMNLNIIIAHKANDCLBLB",
            "nngceckbapebfimnlniiiahkandclblb/popup/index.html",
            "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html#/login",
        ] {
            assert!(stands_in_for_title(title, ID), "{title:?}");
        }
    }

    #[test]
    fn a_real_title_is_kept() {
        for title in [
            "Bitwarden",
            "Unlock your vault",
            "Passkey",
            "Untitled document",
        ] {
            assert!(!stands_in_for_title(title, ID), "{title:?}");
        }
    }
}
