//! Fork (T-812, T-815): PDFs shown in Zephium's own reader.
//!
//! A web PDF arrives from the engine with the bytes of the response the view
//! already received, so a signed-in document needs no second download. Once
//! its address is the tab's committed one, the reader covers the tab's view:
//! the view and its history stay, out of the layout, until another document
//! commits. A PDF from this computer opens in a reader tab of its own.
//!
//! Documents live in memory only, bounded in count and bytes, and go with
//! their tab. Nothing about them is persisted.

use super::*;

use crate::api::{PdfCompletion, PdfDocument};
use zephium_core::item::{same_document, BrowserOwnedTab, TabContent};
use zephium_core::pdf::PdfBytes;

/// Documents held for reader tabs at once.
const MAX_DOCUMENTS: usize = 16;
/// Bytes held for reader tabs at once. The oldest go first; a tab that loses
/// its document shows its page (a web PDF) or that it is gone (a file).
const MAX_DOCUMENT_BYTES: usize = 512 * 1024 * 1024;
/// Web PDFs whose bytes came before their address committed.
const MAX_WAITING: usize = 4;

#[derive(Default)]
pub(super) struct PdfState {
    next: u32,
    documents: std::collections::VecDeque<(ItemId, Arc<PdfDocument>)>,
    waiting: std::collections::VecDeque<(ItemId, url::Url, PdfBytes)>,
}

impl PdfState {
    pub(super) fn retain(&mut self, tabs: impl Fn(ItemId) -> bool) {
        self.documents.retain(|(id, _)| tabs(*id));
        self.waiting.retain(|(id, _, _)| tabs(*id));
    }

    fn serial(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1).max(1);
        self.next
    }

    /// Holds `document` for `id`, replacing what the tab held, and returns
    /// the tabs whose documents went to stay within the bounds.
    fn keep(&mut self, id: ItemId, document: Arc<PdfDocument>) -> Vec<ItemId> {
        self.keep_within(id, document, MAX_DOCUMENTS, MAX_DOCUMENT_BYTES)
    }

    fn keep_within(
        &mut self,
        id: ItemId,
        document: Arc<PdfDocument>,
        max_documents: usize,
        max_bytes: usize,
    ) -> Vec<ItemId> {
        self.documents.retain(|(held, _)| *held != id);
        self.waiting.retain(|(held, _, _)| *held != id);
        self.documents.push_back((id, document));
        let mut bytes: usize = self.documents.iter().map(|(_, d)| d.bytes.len()).sum();
        let mut evicted = Vec::new();
        while self.documents.len() > 1
            && (self.documents.len() > max_documents || bytes > max_bytes)
        {
            if let Some((tab, oldest)) = self.documents.pop_front() {
                bytes -= oldest.bytes.len();
                evicted.push(tab);
            }
        }
        evicted
    }

    fn get(&self, id: ItemId) -> Option<Arc<PdfDocument>> {
        self.documents
            .iter()
            .find(|(held, _)| *held == id)
            .map(|(_, document)| document.clone())
    }

    fn forget(&mut self, id: ItemId) {
        self.documents.retain(|(held, _)| *held != id);
    }

    fn wait(&mut self, id: ItemId, url: url::Url, bytes: PdfBytes) {
        self.waiting.retain(|(held, _, _)| *held != id);
        while self.waiting.len() >= MAX_WAITING {
            self.waiting.pop_front();
        }
        self.waiting.push_back((id, url, bytes));
    }

    fn take_waiting(&mut self, id: ItemId) -> Option<(url::Url, PdfBytes)> {
        let index = self.waiting.iter().position(|(held, _, _)| *held == id)?;
        self.waiting
            .remove(index)
            .map(|(_, url, bytes)| (url, bytes))
    }
}

/// The reader's own command for a page key, when it answers that key.
pub(super) fn reader_command(id: &str) -> Option<&'static str> {
    Some(match id {
        "page.print" => "pdf.print",
        "page.save" => "pdf.save",
        "zoom.in" => "pdf.zoomIn",
        "zoom.out" => "pdf.zoomOut",
        "zoom.reset" => "pdf.zoomReset",
        _ => return None,
    })
}

impl Shell {
    fn tab_is_private(&self, id: ItemId) -> bool {
        self.profile_of_item(id)
            .is_none_or(|profile| self.incognito_profile(profile))
    }

    /// The engine read a PDF for `id`'s current navigation.
    pub(super) fn on_pdf_document(&mut self, id: ItemId, url: String, bytes: PdfBytes) {
        let Ok(url) = url::Url::parse(&url) else {
            return;
        };
        if !navigation::is_allowed(&url)
            || !self
                .items
                .tab(id)
                .is_some_and(|tab| tab.content == TabContent::Web && tab.has_view())
        {
            return;
        }
        let committed = self
            .items
            .tab(id)
            .and_then(|tab| tab.url.as_ref())
            .is_some_and(|committed| same_document(committed, &url));
        if committed {
            self.cover_with_pdf(id, &url, bytes);
        } else {
            self.pdfs.wait(id, url, bytes);
        }
    }

    /// `id` committed `url`: a PDF that came before it is shown now, and a
    /// document the reader no longer covers is let go.
    pub(super) fn pdf_committed(&mut self, id: ItemId, url: &url::Url) {
        if let Some((waiting, bytes)) = self.pdfs.take_waiting(id) {
            if same_document(&waiting, url) {
                self.cover_with_pdf(id, &waiting, bytes);
                return;
            }
        }
        if self.items.tab(id).is_some_and(|tab| tab.pdf.is_none()) {
            self.pdfs.forget(id);
        }
    }

    fn cover_with_pdf(&mut self, id: ItemId, url: &url::Url, bytes: PdfBytes) {
        let serial = self.pdfs.serial();
        let mut address = url.clone();
        address.set_fragment(None);
        let document = Arc::new(PdfDocument {
            name: zephium_core::pdf::file_name_for(url),
            url: Some(address.to_string()),
            bytes,
            private: self.tab_is_private(id),
            serial,
        });
        if !self.items.set_pdf_cover(id, url, serial) {
            return;
        }
        let evicted = self.pdfs.keep(id, document);
        self.release_evicted_pdfs(&evicted);
        let _ = self.relayout();
        self.project_tab(id);
    }

    /// Tabs whose documents went to stay within the bounds: a web PDF's view
    /// comes back with the engine's own viewer.
    fn release_evicted_pdfs(&mut self, evicted: &[ItemId]) {
        let mut uncovered = false;
        for id in evicted {
            if self.items.clear_pdf_cover(*id) {
                uncovered = true;
                self.project_tab(*id);
            }
        }
        if uncovered {
            let _ = self.relayout();
        }
    }

    /// Fork (T-947): the Reader view covers the page of the tab in front, or
    /// lets any tab's page back. Only the tab in front may be covered.
    pub(super) fn reader_cover(&mut self, id: ItemId, covered: bool) {
        let in_front = self
            .windows
            .focused()
            .and_then(|window| window.active)
            .is_some_and(|active| active == id);
        if covered && !in_front {
            crate::diagnostic!("reader: cover outcome=refused reason=not_in_front");
            return;
        }
        if !self.items.set_reader_cover(id, covered) {
            crate::diagnostic!("reader: cover outcome=unchanged covered={covered}");
            return;
        }
        crate::diagnostic!("reader: cover outcome=applied covered={covered}");
        let _ = self.relayout();
    }

    /// The tab in front shows Zephium's reader: a PDF tab, or a web tab the
    /// reader covers.
    pub(super) fn pdf_reader_in_front(&self) -> bool {
        self.windows
            .focused()
            .filter(|_| self.browser_page.is_none())
            .and_then(|window| window.active)
            .and_then(|id| self.items.tab(id))
            .is_some_and(|tab| {
                tab.pdf.is_some() || tab.content == TabContent::BrowserOwned(BrowserOwnedTab::Pdf)
            })
    }

    /// Opens a PDF from this computer in a reader tab of the focused window.
    pub(super) fn open_pdf_tab(&mut self, name: String, bytes: PdfBytes) -> OperationDisposition {
        let Some((profile, space)) = self
            .windows
            .focused()
            .map(|window| (window.profile, window.space))
        else {
            return operation_result(OperationOutcome::Rejected, OperationReason::NoFocusedWindow);
        };
        if self.profile_deletion_quarantines(profile) {
            return operation_result(OperationOutcome::Rejected, OperationReason::InvalidScope);
        }
        let previous_active = self.windows.focused().and_then(|window| window.active);
        let previous_page = self.browser_page;
        let previous_recent = self.residency.recent.clone();
        let id = ItemId::generate();
        let title = if name.trim().is_empty() {
            "document.pdf".to_owned()
        } else {
            name
        };
        if !self.items.insert_pdf_tab(
            id,
            Placement::Space {
                space,
                section: SpaceSection::Today,
            },
            &title,
        ) {
            return operation_result(
                OperationOutcome::Rejected,
                OperationReason::ItemLimitReached,
            );
        }
        let serial = self.pdfs.serial();
        let document = Arc::new(PdfDocument {
            name: title,
            url: None,
            bytes,
            private: self.incognito_profile(profile),
            serial,
        });
        let evicted = self.pdfs.keep(id, document);
        self.release_evicted_pdfs(&evicted);
        self.browser_page = None;
        self.browser_return = None;
        self.browser_after_return = None;
        let effects = self.focus_tab(id);
        let native = self.commit(effects);
        if native.rejected {
            let _ = self.items.remove(id);
            self.pdfs.forget(id);
            if let Some(window) = self.windows.focused_mut() {
                window.active = previous_active;
            }
            if let Some(previous) = previous_active {
                self.items.set_lifecycle(previous, Lifecycle::Active);
            }
            self.residency.recent = previous_recent;
            self.browser_page = previous_page;
            self.schedule_persist();
            self.project_items();
            self.project_browser_page();
        }
        mutation_result(native)
    }

    /// The document a reader shows for `id`, if the tab is one of the focused
    /// window's and still shows it: a PDF tab, or a web tab the reader covers
    /// with that very document.
    pub(super) fn pdf_document(&mut self, id: ItemId, done: PdfCompletion) {
        let document = self.pdfs.get(id).filter(|document| {
            self.item_in_focused_scope(id)
                && self.items.tab(id).is_some_and(|tab| match tab.content {
                    TabContent::BrowserOwned(BrowserOwnedTab::Pdf) => true,
                    TabContent::Web => tab
                        .pdf
                        .as_ref()
                        .is_some_and(|cover| cover.document == document.serial),
                    _ => false,
                })
        });
        done.finish(document);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(serial: u32, len: usize) -> Arc<PdfDocument> {
        let mut bytes = b"%PDF-1.7\n".to_vec();
        bytes.resize(len.max(9), b'0');
        Arc::new(PdfDocument {
            name: "a.pdf".into(),
            url: None,
            bytes: PdfBytes::new(bytes).unwrap(),
            private: false,
            serial,
        })
    }

    #[test]
    fn documents_are_bounded_in_count_oldest_first() {
        let mut state = PdfState::default();
        let ids: Vec<ItemId> = (0..=MAX_DOCUMENTS as u128)
            .map(|n| ItemId::from(100 + n))
            .collect();
        let mut evicted = Vec::new();
        for (n, id) in ids.iter().enumerate() {
            evicted.extend(state.keep(*id, document(n as u32 + 1, 16)));
        }
        assert_eq!(evicted, vec![ids[0]]);
        assert!(state.get(ids[0]).is_none());
        assert!(state.get(*ids.last().unwrap()).is_some());
    }

    #[test]
    fn documents_are_bounded_in_bytes_but_the_newest_stays() {
        let mut state = PdfState::default();
        for n in 1..=3 {
            assert!(state
                .keep_within(ItemId::from(n), document(n as u32, 100), 16, 300)
                .is_empty());
        }
        assert_eq!(
            state.keep_within(ItemId::from(4), document(4, 100), 16, 300),
            vec![ItemId::from(1)]
        );
        // One document larger than the whole budget still shows.
        assert_eq!(
            state.keep_within(ItemId::from(5), document(5, 1000), 16, 300),
            vec![ItemId::from(2), ItemId::from(3), ItemId::from(4)]
        );
        assert!(state.get(ItemId::from(5)).is_some());
    }

    #[test]
    fn a_tab_holds_one_document_and_its_waiting_bytes_are_spent_once() {
        let mut state = PdfState::default();
        let id = ItemId::from(7);
        state.keep(id, document(1, 16));
        state.keep(id, document(2, 16));
        assert_eq!(state.documents.len(), 1);
        assert_eq!(state.get(id).map(|d| d.serial), Some(2));

        let url = url::Url::parse("https://a.example/x.pdf").unwrap();
        state.wait(
            id,
            url.clone(),
            PdfBytes::new(b"%PDF-1.4".to_vec()).unwrap(),
        );
        assert_eq!(state.take_waiting(id).map(|(u, _)| u), Some(url));
        assert!(state.take_waiting(id).is_none());
    }

    #[test]
    fn waiting_bytes_are_bounded() {
        let mut state = PdfState::default();
        let url = url::Url::parse("https://a.example/x.pdf").unwrap();
        for n in 0..(MAX_WAITING as u128 + 3) {
            state.wait(
                ItemId::from(n),
                url.clone(),
                PdfBytes::new(b"%PDF-1.4".to_vec()).unwrap(),
            );
        }
        assert_eq!(state.waiting.len(), MAX_WAITING);
        assert!(state.take_waiting(ItemId::from(0)).is_none());
    }

    #[test]
    fn retain_lets_closed_tabs_go() {
        let mut state = PdfState::default();
        state.keep(ItemId::from(1), document(1, 16));
        state.keep(ItemId::from(2), document(2, 16));
        state.retain(|id| id == ItemId::from(2));
        assert!(state.get(ItemId::from(1)).is_none());
        assert!(state.get(ItemId::from(2)).is_some());
    }
}
