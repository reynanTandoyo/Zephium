//! Page translation (fork T-959): runs one closed `PageTranslateOp` on a tab's
//! document and hands the hostile answer back, bound to the committed
//! navigation. Nothing here reads or keeps page text; the shell decodes the
//! answer under `page_translate`'s ceilings.

use zephium_core::ids::ItemId;

use super::EngineHost;
use crate::page_translate::{
    script, PageTranslateDone, PageTranslateFailure, PageTranslateOp, MAX_WIRE_BYTES,
};

/// One diagnostics line: ids, counts and closed words only.
fn note(line: &str) {
    eprintln!("engine: page translate: {line}");
}

impl EngineHost {
    /// Runs `op` on `id`'s committed document. A document other than
    /// `expect` (when given) is a changed page; `done` never runs for a page
    /// that navigated while the script ran, except as `PageChanged`.
    pub(crate) fn page_translate(
        &mut self,
        id: ItemId,
        expect: Option<u64>,
        op: PageTranslateOp,
        done: PageTranslateDone,
    ) {
        let Some(view) = self.views.get(&id) else {
            note("refused reason=no-view");
            return done(Err(PageTranslateFailure::PageChanged));
        };
        let Some(committed) = view.navigation.current_committed() else {
            note("refused reason=not-committed");
            return done(Err(PageTranslateFailure::PageChanged));
        };
        let epoch = committed.presentation_id().into_raw();
        if expect.is_some_and(|expected| expected != epoch) {
            note("refused reason=epoch");
            return done(Err(PageTranslateFailure::PageChanged));
        }
        let Some(script) = script(&op) else {
            note("refused reason=bounds");
            return done(Err(PageTranslateFailure::Unavailable));
        };
        let navigation = view.navigation.clone();
        let done = std::sync::Arc::new(std::sync::Mutex::new(Some(done)));
        let on_result = done.clone();
        let started = view.evaluate_script_with_callback(&script, move |result| {
            let answer = if !navigation.is_current(committed) {
                Err(PageTranslateFailure::PageChanged)
            } else if result.len() > MAX_WIRE_BYTES {
                Err(PageTranslateFailure::Unavailable)
            } else {
                Ok((epoch, result))
            };
            if let Some(done) = on_result.lock().ok().and_then(|mut done| done.take()) {
                done(answer);
            }
        });
        if started.is_err() {
            note("refused reason=script-start");
            if let Some(done) = done.lock().ok().and_then(|mut done| done.take()) {
                done(Err(PageTranslateFailure::Unavailable));
            }
        }
    }
}
