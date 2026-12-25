//! Fork (T-796): an extension page asked for in a new window (a password manager's passkey or
//! unlock popout) opens as a tab on Windows (T-650). Closing that tab hands the window back to
//! the tab that opened it, as closing Chrome's popout window returns to the page underneath,
//! never to whichever neighbour the closed tab happened to sit beside.
//!
//! Fork (T-1190): the page a passkey request opens floats over the website that asked, as a
//! Glance does, instead of opening as a tab. Every other extension page stays a tab.

use zephium_core::ids::{ItemId, ProfileId, SpaceId};
use zephium_core::items::Effect;
use zephium_core::navigation::extension_document_id;

use super::Shell;

/// Whether `url` is an extension's own page opened for a website's passkey request. Bitwarden
/// names it twice: `singleActionPopout=vault_Fido2Popout_<session>` and the route `#/fido2`. A
/// locked vault asks for its password on the same page first.
fn passkey_popout(url: &str) -> bool {
    url::Url::parse(url.trim()).ok().is_some_and(|url| {
        extension_document_id(&url).is_some()
            && (url.query_pairs().any(|(key, value)| {
                key == "singleActionPopout" && value.starts_with("vault_Fido2Popout")
            }) || url
                .fragment()
                .and_then(|route| route.split('?').next())
                .is_some_and(|route| route == "/fido2"))
    })
}

impl Shell {
    /// Floats a passkey page over the page `source` that asked for it. `false` when `url` is no
    /// such page or cannot float here: it then opens as a tab.
    pub(super) fn float_passkey_popout(&mut self, source: ItemId, url: &str) -> bool {
        passkey_popout(url) && self.open_popout_glance(source, url)
    }

    /// Remembers that the tab `popout`, opened for `url`, was asked for by `opener`, when `url`
    /// is an extension's own page.
    pub(super) fn note_extension_popout(&mut self, opener: ItemId, popout: ItemId, url: &str) {
        let extension_page = url::Url::parse(url.trim())
            .ok()
            .is_some_and(|url| extension_document_id(&url).is_some());
        if extension_page && opener != popout {
            self.extension_popout_openers.insert(popout, opener);
        }
    }

    /// The tab that opened the popout `id`, forgotten from now on. None when `id` is no popout,
    /// or no longer shows an extension page (the person took the tab elsewhere).
    pub(super) fn take_extension_popout_opener(&mut self, id: ItemId) -> Option<ItemId> {
        let opener = self.extension_popout_openers.remove(&id)?;
        let still_popout = self
            .items
            .tab(id)
            .and_then(|tab| tab.url.as_ref())
            .is_none_or(|url| extension_document_id(url).is_some());
        still_popout.then_some(opener)
    }

    /// A removed tab is no popout any more.
    pub(super) fn forget_extension_popout(&mut self, id: ItemId) {
        self.extension_popout_openers.remove(&id);
    }

    /// Who takes over from a closed active tab: the tab that opened it when it was an extension
    /// popout and that tab is still open in this window's space, otherwise the person's choice.
    pub(super) fn take_over_from_popout(
        &mut self,
        opener: Option<ItemId>,
        profile: ProfileId,
        space: SpaceId,
        at: Option<usize>,
    ) -> Vec<Effect> {
        match opener.filter(|opener| self.item_in_scope(*opener, profile, space)) {
            Some(opener) => self.focus_tab(opener),
            None => self.take_over(profile, space, at),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::passkey_popout;

    const PAGE: &str = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html";

    #[test]
    fn only_an_extension_s_passkey_page_is_one() {
        for url in [
            "?uilocation=popout&singleActionPopout=vault_Fido2Popout_s1#/fido2?sessionId=s1",
            "?singleActionPopout=vault_Fido2Popout_s1#/lock",
            "?uilocation=popout#/fido2",
        ] {
            assert!(passkey_popout(&format!("{PAGE}{url}")), "{url}");
        }
        for url in [
            "",
            "#/lock",
            "?uilocation=popout&singleActionPopout=auth_unlockExtension#/lock",
            "#/tabs/vault?next=/fido2",
            "#/fido2-settings",
        ] {
            assert!(!passkey_popout(&format!("{PAGE}{url}")), "{url}");
        }
        assert!(!passkey_popout(
            "https://example.org/?singleActionPopout=vault_Fido2Popout_s1#/fido2"
        ));
    }
}
