//! Whole-page translation (fork T-959). The engine collects a tab's visible
//! text nodes through a closed script, the person's Page model translates them
//! in bounded batches through the page-assist service, and the engine writes
//! the accepted strings back by handle. Page text is untrusted data at every
//! step: it is validated on the way in, wrapped as data for the model, and
//! validated again on the way out. The original text is kept in the page so
//! "Show original" and "Close" restore it without another model call.

use super::*;
use serde::{Deserialize, Serialize};

/// One diagnostics line: counts and closed words only, never URLs or text.
fn note(line: std::fmt::Arguments<'_>) {
    write_diagnostic(line);
}

/// How one translation pass ended. Closed; never page or provider text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageTranslateOutcomeV1 {
    /// The page is translated; `partial` says whether some text was left.
    Translated,
    /// The page declares the target language already.
    SameLanguage,
    /// No visible text worth translating.
    NothingToTranslate,
    /// AI is switched off.
    AiOff,
    /// No model is configured for Ask Zephium.
    NoModel,
    /// A private window: nothing is sent to a model.
    Private,
    /// An internal, viewer or other non-web page.
    NotWeb,
    /// A bank, payment, health or government site.
    Sensitive,
    /// The page is still loading.
    Loading,
    /// A pass is already running on this tab.
    Busy,
    /// The tab navigated or closed.
    PageChanged,
    /// The model call failed (key, credit, network, limits).
    ModelError,
    /// The language is not one Zephium offers.
    InvalidLanguage,
    /// Anything else; the page is back to its original text.
    Failed,
}

/// The result of one translation pass, for the translate bar.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct PageTranslateV1 {
    pub(crate) tab: String,
    pub(crate) outcome: PageTranslateOutcomeV1,
    /// The page's declared language, a lowercase primary subtag, when it has one.
    pub(crate) source_lang: Option<String>,
    pub(crate) target_lang: String,
    /// Text nodes translated.
    pub(crate) segments: u32,
    /// Some text stayed original: a failed batch or more text than one pass takes.
    pub(crate) partial: bool,
}

/// Tells the frame that a pass it did not start translated a page: closed
/// values only, never page text or an address.
#[cfg(feature = "work-product")]
#[derive(Clone, Serialize)]
struct PageTranslated<'a> {
    tab: &'a str,
    target_lang: &'a str,
    source_lang: Option<&'a str>,
    partial: bool,
}

/// Shows the translate bar for a finished pass; other outcomes show nothing.
#[cfg(feature = "work-product")]
pub(crate) fn announce(app: &tauri::AppHandle, done: &PageTranslateV1) {
    if done.outcome != PageTranslateOutcomeV1::Translated {
        return;
    }
    crate::emit_to_privileged(
        app,
        crate::MAIN_LABEL,
        crate::EVENT_PAGE_TRANSLATED,
        &PageTranslated {
            tab: &done.tab,
            target_lang: &done.target_lang,
            source_lang: done.source_lang.as_deref(),
            partial: done.partial,
        },
    );
}

fn result(
    tab: &str,
    target: &str,
    outcome: PageTranslateOutcomeV1,
    source_lang: Option<String>,
    segments: u32,
    partial: bool,
) -> PageTranslateV1 {
    PageTranslateV1 {
        tab: tab.to_owned(),
        outcome,
        source_lang,
        target_lang: target.to_owned(),
        segments,
        partial,
    }
}

/// The closed outcome of a refused or failed admission or model call.
fn outcome_of_fault(fault: zephium_ipc::page_assist::PageAssistFaultV1) -> PageTranslateOutcomeV1 {
    use zephium_ipc::page_assist::PageAssistFaultV1 as Fault;
    match fault {
        Fault::AiOff => PageTranslateOutcomeV1::AiOff,
        Fault::NoModel => PageTranslateOutcomeV1::NoModel,
        Fault::Private => PageTranslateOutcomeV1::Private,
        Fault::NotWeb | Fault::Unsupported => PageTranslateOutcomeV1::NotWeb,
        Fault::Sensitive => PageTranslateOutcomeV1::Sensitive,
        Fault::Loading => PageTranslateOutcomeV1::Loading,
        Fault::PageChanged | Fault::Invalid => PageTranslateOutcomeV1::PageChanged,
        Fault::Model { .. } | Fault::TimedOut => PageTranslateOutcomeV1::ModelError,
        _ => PageTranslateOutcomeV1::Failed,
    }
}

/// The page already declares the target language: compares primary subtags.
fn same_language(source: &str, target: &str) -> bool {
    let primary = |tag: &str| {
        tag.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    !source.is_empty() && primary(source) == primary(target)
}

#[cfg(feature = "work-product")]
mod product {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use zephium_core::ids::ItemId;
    use zephium_engine::page_translate::{parse_applied, parse_collect, PageTranslateOp};
    use zephium_work_composition::page_assist::translate::{
        plan_batches, target_name, translate_batch,
    };

    /// Longest wait for the page to answer one script.
    const PAGE_WAIT: Duration = Duration::from_secs(10);
    /// Model calls in flight at once for one page.
    const IN_FLIGHT: usize = 3;
    /// Tabs with a pass running, so one tab never runs two.
    static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    /// The document each translated tab's page state belongs to.
    static TRANSLATED: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    /// Tabs whose running pass the person closed.
    static CANCELLED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    const MAX_TRACKED: usize = 256;

    /// One batch's source range and the model's accepted strings or fault.
    type BatchDone = (
        std::ops::Range<usize>,
        Result<Vec<String>, zephium_ipc::page_assist::PageAssistFaultV1>,
    );

    struct Running(String);

    impl Running {
        fn begin(tab: &str) -> Option<Self> {
            let mut running = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
            running
                .get_or_insert_with(HashSet::new)
                .insert(tab.to_owned())
                .then(|| Self(tab.to_owned()))
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            let mut running = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(set) = running.as_mut() {
                set.remove(&self.0);
            }
            drop(running);
            let mut cancelled = CANCELLED.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(set) = cancelled.as_mut() {
                set.remove(&self.0);
            }
        }
    }

    /// Whether the person closed the bar while this tab's pass runs.
    fn cancelled(tab: &str) -> bool {
        CANCELLED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(|set| set.contains(tab))
    }

    /// Asks a running pass on `tab` to stop; true when one was running.
    fn cancel(tab: &str) -> bool {
        let running = RUNNING
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(|set| set.contains(tab));
        if running {
            CANCELLED
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_or_insert_with(HashSet::new)
                .insert(tab.to_owned());
        }
        running
    }

    fn remember(tab: &str, epoch: Option<u64>) {
        let mut translated = TRANSLATED.lock().unwrap_or_else(|p| p.into_inner());
        let map = translated.get_or_insert_with(HashMap::new);
        match epoch {
            Some(epoch) => {
                if map.len() >= MAX_TRACKED && !map.contains_key(tab) {
                    map.clear();
                }
                map.insert(tab.to_owned(), epoch);
            }
            None => {
                map.remove(tab);
            }
        }
    }

    fn epoch_of(tab: &str) -> Option<u64> {
        TRANSLATED
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .and_then(|map| map.get(tab).copied())
    }

    /// Runs one closed step on the page and waits for the hostile answer.
    async fn step(
        engine: &Arc<zephium_engine::WebviewEngine>,
        item: ItemId,
        expect: Option<u64>,
        op: PageTranslateOp,
    ) -> Option<(u64, String)> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        engine.page_translate(item, expect, op, move |answer| {
            let _ = sender.send(answer);
        });
        match tokio::time::timeout(PAGE_WAIT, receiver).await {
            Ok(Ok(Ok(answer))) => Some(answer),
            _ => None,
        }
    }

    pub(super) async fn run(tab: String, target: String) -> PageTranslateV1 {
        let started = Instant::now();
        let Some(language) = target_name(&target) else {
            return result(
                &tab,
                &target,
                PageTranslateOutcomeV1::InvalidLanguage,
                None,
                0,
                false,
            );
        };
        let finish = |outcome: PageTranslateOutcomeV1,
                      source: Option<String>,
                      segments: u32,
                      partial: bool| {
            note(format_args!(
                "translate: pass segments={segments} outcome={outcome:?} partial={partial} ms={}",
                started.elapsed().as_millis()
            ));
            result(&tab, &target, outcome, source, segments, partial)
        };
        let (Some(item), Some(engine), Some(service)) = (
            ItemId::parse(&tab),
            page_assist::engine(),
            page_assist::translate_service(),
        ) else {
            return finish(PageTranslateOutcomeV1::Failed, None, 0, false);
        };
        let Some(_running) = Running::begin(&tab) else {
            return finish(PageTranslateOutcomeV1::Busy, None, 0, false);
        };
        let profile = match service.translate_admit(&tab).await {
            Ok(profile) => profile,
            Err(fault) => return finish(outcome_of_fault(fault), None, 0, false),
        };
        let Some((epoch, raw)) = step(&engine, item, None, PageTranslateOp::Collect).await else {
            return finish(PageTranslateOutcomeV1::PageChanged, None, 0, false);
        };
        let Some(collected) = parse_collect(&raw) else {
            // A refused answer may still have changed nothing, but be sure.
            let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
            return finish(PageTranslateOutcomeV1::Failed, None, 0, false);
        };
        let source = (!collected.lang.is_empty()).then(|| collected.lang.clone());
        if collected.texts.is_empty() {
            let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
            return finish(PageTranslateOutcomeV1::NothingToTranslate, source, 0, false);
        }
        if same_language(&collected.lang, &target) {
            let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
            return finish(PageTranslateOutcomeV1::SameLanguage, source, 0, false);
        }
        let model = match service.translate_model(&profile).await {
            Ok(model) => model,
            Err(fault) => {
                let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
                return finish(outcome_of_fault(fault), source, 0, false);
            }
        };
        let texts = Arc::new(collected.texts);
        let mut batches = plan_batches(&texts).into_iter();
        let mut tasks: tokio::task::JoinSet<BatchDone> = tokio::task::JoinSet::new();
        let spawn_next =
            |tasks: &mut tokio::task::JoinSet<BatchDone>,
             batches: &mut std::vec::IntoIter<std::ops::Range<usize>>| {
                if let Some(range) = batches.next() {
                    let (model, texts) = (model.clone(), texts.clone());
                    tasks.spawn(async move {
                        let outcome =
                            translate_batch(&model, language, &texts[range.clone()]).await;
                        (range, outcome)
                    });
                }
            };
        for _ in 0..IN_FLIGHT {
            spawn_next(&mut tasks, &mut batches);
        }
        let mut translated = 0u32;
        let mut failed = false;
        let mut model_failure = None;
        while let Some(done) = tasks.join_next().await {
            if cancelled(&tab) {
                tasks.abort_all();
                let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
                remember(&tab, None);
                return finish(PageTranslateOutcomeV1::Failed, source, 0, false);
            }
            let Ok((range, outcome)) = done else {
                failed = true;
                continue;
            };
            let strings = match outcome {
                Ok(strings) => strings,
                Err(fault) => {
                    // One failed batch stops the pass: the rest would likely
                    // fail the same way (key, credit, limits).
                    failed = true;
                    model_failure.get_or_insert(fault);
                    tasks.abort_all();
                    continue;
                }
            };
            let count = strings.len();
            let applied = step(
                &engine,
                item,
                Some(epoch),
                PageTranslateOp::Apply {
                    offset: range.start,
                    texts: strings,
                },
            )
            .await
            .and_then(|(_, raw)| parse_applied(&raw));
            match applied {
                Some(_) => {
                    translated = translated.saturating_add(count as u32);
                    if !failed {
                        spawn_next(&mut tasks, &mut batches);
                    }
                }
                None => {
                    // The page navigated, or the batch could not be applied.
                    failed = true;
                    tasks.abort_all();
                    model_failure
                        .get_or_insert(zephium_ipc::page_assist::PageAssistFaultV1::PageChanged);
                }
            }
        }
        if cancelled(&tab) {
            let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
            remember(&tab, None);
            return finish(PageTranslateOutcomeV1::Failed, source, 0, false);
        }
        if translated == 0 {
            let _ = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
            remember(&tab, None);
            let fault =
                model_failure.unwrap_or(zephium_ipc::page_assist::PageAssistFaultV1::Unavailable);
            return finish(outcome_of_fault(fault), source, 0, false);
        }
        remember(&tab, Some(epoch));
        finish(
            PageTranslateOutcomeV1::Translated,
            source,
            translated,
            failed || collected.more || (translated as usize) < texts.len(),
        )
    }

    pub(super) async fn show(tab: String, translated: bool) -> bool {
        let (Some(item), Some(engine), Some(epoch)) =
            (ItemId::parse(&tab), page_assist::engine(), epoch_of(&tab))
        else {
            return false;
        };
        let answer = step(
            &engine,
            item,
            Some(epoch),
            PageTranslateOp::Show { translated },
        )
        .await;
        let ok = answer.and_then(|(_, raw)| parse_applied(&raw)).is_some();
        note(format_args!(
            "translate: show translated={translated} ok={ok}"
        ));
        ok
    }

    pub(super) async fn close(tab: String) -> bool {
        // A pass still running stops and restores the page itself.
        if cancel(&tab) {
            return true;
        }
        let epoch = epoch_of(&tab);
        remember(&tab, None);
        let (Some(item), Some(engine), Some(epoch)) =
            (ItemId::parse(&tab), page_assist::engine(), epoch)
        else {
            return true;
        };
        // A navigated tab has nothing to restore; the answer is a changed page.
        let answer = step(&engine, item, Some(epoch), PageTranslateOp::Close).await;
        let restored = answer.and_then(|(_, raw)| parse_applied(&raw));
        note(format_args!(
            "translate: close restored={}",
            restored.unwrap_or(0)
        ));
        true
    }
}

/// The pass the button starts, without the window check, for the AI tool too.
#[cfg(feature = "work-product")]
pub(crate) async fn run_translation(tab: String, target: String) -> PageTranslateV1 {
    product::run(tab, target).await
}

/// Translates the visible text of `tab` into `target` (a language tag from
/// Zephium's list), writing the translation into the page in place.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_translate_run(
    caller: WebviewWindow,
    tab: String,
    target: String,
) -> PageTranslateV1 {
    if !page_assist::allowed(&caller, "page_translate_run") || tab.len() > 64 || target.len() > 16 {
        return result(
            &tab,
            &target,
            PageTranslateOutcomeV1::Failed,
            None,
            0,
            false,
        );
    }
    #[cfg(feature = "work-product")]
    {
        run_translation(tab, target).await
    }
    #[cfg(not(feature = "work-product"))]
    {
        result(
            &tab,
            &target,
            PageTranslateOutcomeV1::Failed,
            None,
            0,
            false,
        )
    }
}

/// Shows the translation (`translated`) or the original text of `tab`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_translate_show(
    caller: WebviewWindow,
    tab: String,
    translated: bool,
) -> bool {
    if !page_assist::allowed(&caller, "page_translate_show") || tab.len() > 64 {
        return false;
    }
    #[cfg(feature = "work-product")]
    {
        product::show(tab, translated).await
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = (tab, translated);
        false
    }
}

/// Restores the original text of `tab` and forgets the translation.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_translate_close(caller: WebviewWindow, tab: String) -> bool {
    if !page_assist::allowed(&caller, "page_translate_close") || tab.len() > 64 {
        return false;
    }
    #[cfg(feature = "work-product")]
    {
        product::close(tab).await
    }
    #[cfg(not(feature = "work-product"))]
    {
        let _ = tab;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_ipc::page_assist::PageAssistFaultV1 as Fault;

    #[test]
    fn faults_map_to_closed_outcomes() {
        assert_eq!(
            outcome_of_fault(Fault::NoModel),
            PageTranslateOutcomeV1::NoModel
        );
        assert_eq!(
            outcome_of_fault(Fault::AiOff),
            PageTranslateOutcomeV1::AiOff
        );
        assert_eq!(
            outcome_of_fault(Fault::Private),
            PageTranslateOutcomeV1::Private
        );
        assert_eq!(
            outcome_of_fault(Fault::Sensitive),
            PageTranslateOutcomeV1::Sensitive
        );
        assert_eq!(
            outcome_of_fault(Fault::NotWeb),
            PageTranslateOutcomeV1::NotWeb
        );
        assert_eq!(
            outcome_of_fault(Fault::TimedOut),
            PageTranslateOutcomeV1::ModelError
        );
        assert_eq!(
            outcome_of_fault(Fault::NoAnswer),
            PageTranslateOutcomeV1::Failed
        );
    }

    #[test]
    fn same_language_compares_primary_subtags() {
        assert!(same_language("de", "de"));
        assert!(same_language("pt", "pt-BR"));
        assert!(same_language("zh", "zh-TW"));
        assert!(!same_language("", "de"));
        assert!(!same_language("en", "de"));
    }
}
