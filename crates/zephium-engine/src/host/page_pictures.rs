//! Fork (T-1231): the pictures of a tab's article for Reader view, bound to
//! the document the reader has read.

use zephium_core::ids::ItemId;

use super::EngineHost;
use crate::page_pictures::PageItem;

impl EngineHost {
    /// The texts and pictures of `id`'s document at `epoch`; nothing for
    /// another document or where the platform has no such way.
    pub(crate) fn page_pictures(
        &self,
        id: ItemId,
        epoch: u64,
        done: Box<dyn FnOnce(Vec<PageItem>) + Send>,
    ) {
        #[cfg(target_os = "windows")]
        if let Some(view) = self.views.get(&id) {
            if let Some(committed) = view
                .navigation
                .current_committed()
                .filter(|committed| committed.presentation_id().into_raw() == epoch)
            {
                let navigation = view.navigation.clone();
                let current = std::rc::Rc::new(move || navigation.is_current(committed));
                return crate::platform::imp::page_pictures(&view.view, current, done);
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (id, epoch);
        done(Vec::new());
    }
}
