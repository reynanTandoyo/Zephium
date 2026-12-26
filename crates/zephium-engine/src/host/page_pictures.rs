//! Fork (T-1231, T-1244): the text and the pictures of a tab's article for
//! Reader view, bound to the document the reader was opened on.

use zephium_core::ids::ItemId;

use super::EngineHost;
use crate::page_article::ArticleBlock;
use crate::page_pictures::PageItem;

/// Whether the document a read was made for is still the one shown.
#[cfg(target_os = "windows")]
type StillCurrent = std::rc::Rc<dyn Fn() -> bool>;

impl EngineHost {
    /// The blocks of the article of `id`'s document at `epoch`; nothing for
    /// another document or where the platform has no such way.
    pub(crate) fn page_article(
        &self,
        id: ItemId,
        epoch: u64,
        done: Box<dyn FnOnce(Vec<ArticleBlock>) + Send>,
    ) {
        #[cfg(target_os = "windows")]
        if let Some((view, current)) = self.document_at(id, epoch) {
            return crate::platform::imp::page_article(view, current, done);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (id, epoch);
        done(Vec::new());
    }

    /// The view of `id` while it shows the document of `epoch`, and whether it
    /// still does.
    #[cfg(target_os = "windows")]
    fn document_at(&self, id: ItemId, epoch: u64) -> Option<(&wry::WebView, StillCurrent)> {
        let view = self.views.get(&id)?;
        let committed = view
            .navigation
            .current_committed()
            .filter(|committed| committed.presentation_id().into_raw() == epoch)?;
        let navigation = view.navigation.clone();
        let current = std::rc::Rc::new(move || navigation.is_current(committed));
        Some((&view.view, current))
    }

    /// The texts and pictures of `id`'s document at `epoch`; nothing for
    /// another document or where the platform has no such way.
    pub(crate) fn page_pictures(
        &self,
        id: ItemId,
        epoch: u64,
        done: Box<dyn FnOnce(Vec<PageItem>) + Send>,
    ) {
        #[cfg(target_os = "windows")]
        if let Some((view, current)) = self.document_at(id, epoch) {
            return crate::platform::imp::page_pictures(view, current, done);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = (id, epoch);
        done(Vec::new());
    }
}
