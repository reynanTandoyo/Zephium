//! Fork (T-796): an extension page asked for in a new window (a password manager's passkey or
//! unlock popout) opens as a tab on Windows (T-650). Closing that tab hands the window back to
//! the tab that opened it, as closing Chrome's popout window returns to the page underneath,
//! never to whichever neighbour the closed tab happened to sit beside.

use zephium_core::ids::{ItemId, ProfileId, SpaceId};
use zephium_core::items::Effect;
use zephium_core::navigation::extension_document_id;

use super::Shell;

impl Shell {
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
