//! Bounded local-only PDF host store and privileged IPC (`T-257` / `T-284` /
//! `T-290`; fork `T-812` / `T-815`).
//!
//! Security model (`docs/fork-pdf-reader.md`):
//! - Only `CallerPolicy::Main` chrome may invoke these commands.
//! - Arbitrary filesystem paths from JS are never accepted: opening and
//!   saving always go through native dialogs, and the bytes written are the
//!   ones this store holds, never bytes sent back by the page.
//! - Every PDF payload is checked for the `%PDF-` signature and capped at
//!   [`MAX_PDF_BYTES`] (128 MiB).
//! - Plain-text extraction for Work / Ask-AI is strictly bounded and treated as
//!   untrusted data, and never offered for a private window's document.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{Manager, WebviewWindow};

use crate::{authorize, CallerPolicy};

/// Maximum accepted PDF file size (128 MiB), shared with the engine.
pub const MAX_PDF_BYTES: usize = zephium_core::pdf::MAX_PDF_BYTES;
/// Maximum bytes returned in one `pdf_read_chunk` IPC call (4 MiB).
pub const MAX_CHUNK_BYTES: usize = 4 * 1024 * 1024;
/// Maximum simultaneously open PDF documents held in host memory.
pub const MAX_OPEN_PDFS: usize = 16;
/// Maximum extracted UTF-8 characters returned to Work / Ask-AI (`T-290`).
pub const MAX_PDF_TEXT_CHARS: usize = 200_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PdfDocumentMetaView {
    pub document_id: String,
    pub filename: String,
    pub byte_len: u32,
    /// Save writes without asking: the person already chose where.
    pub can_save_in_place: bool,
    /// Opened in a private window: the reader keeps nothing about it.
    #[serde(default)]
    pub private: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PdfChunkView {
    pub document_id: String,
    pub offset: u32,
    pub total_bytes: u32,
    pub base64: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PdfTextExtractView {
    pub document_id: String,
    pub text: String,
    pub truncated: bool,
}

struct PdfEntry {
    filename: String,
    bytes: Arc<[u8]>,
    /// Where Save writes: the place the person last chose for this document.
    save_path: Option<PathBuf>,
    /// Opened while a private window was in front. Ask Zephium's PDF tools
    /// never list or read such a document.
    private: bool,
}

#[derive(Default)]
struct StoreState {
    order: VecDeque<String>,
    entries: HashMap<String, PdfEntry>,
}

struct PdfStore {
    next_id: AtomicU64,
    state: Mutex<StoreState>,
}

impl PdfStore {
    fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            state: Mutex::new(StoreState::default()),
        }
    }

    fn insert(
        &self,
        filename: String,
        bytes: Arc<[u8]>,
        private: bool,
    ) -> Result<PdfDocumentMetaView, &'static str> {
        validate_pdf_bytes(&bytes)?;
        let id = format!("pdf-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let byte_len = u32::try_from(bytes.len()).map_err(|_| "pdf too large")?;
        let filename = safe_file_name(&filename);
        let meta = PdfDocumentMetaView {
            document_id: id.clone(),
            filename: filename.clone(),
            byte_len,
            can_save_in_place: false,
            private,
        };
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while state.order.len() >= MAX_OPEN_PDFS {
            if let Some(oldest) = state.order.pop_front() {
                state.entries.remove(&oldest);
            }
        }
        state.order.push_back(id.clone());
        state.entries.insert(
            id,
            PdfEntry {
                filename,
                bytes,
                save_path: None,
                private,
            },
        );
        Ok(meta)
    }
    /// The open documents that are not private, newest first, at most `max`:
    /// document id and file name, never a path.
    #[cfg(any(feature = "work-product", test))]
    fn open_documents(&self, max: usize) -> Vec<(String, String)> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state
            .order
            .iter()
            .rev()
            .filter_map(|id| {
                let entry = state.entries.get(id).filter(|entry| !entry.private)?;
                Some((id.clone(), entry.filename.clone()))
            })
            .take(max)
            .collect()
    }

    /// At most `max_chars` characters of a non-private document's text from
    /// character `from_char`, and whether more text follows.
    #[cfg(any(feature = "work-product", test))]
    fn text_range(
        &self,
        document_id: &str,
        from_char: usize,
        max_chars: usize,
    ) -> Option<(String, bool)> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = state
            .entries
            .get(document_id)
            .filter(|entry| !entry.private)?;
        let (text, extractor_cut) = extract_bounded_pdf_text(&entry.bytes, MAX_PDF_TEXT_CHARS);
        let mut rest = text.chars().skip(from_char);
        let window: String = rest.by_ref().take(max_chars).collect();
        let more = rest.next().is_some() || (extractor_cut && !window.is_empty());
        Some((window, more))
    }

    fn read_chunk(&self, document_id: &str, offset: u32, len: u32) -> Option<PdfChunkView> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = state.entries.get(document_id)?;
        let total = entry.bytes.len();
        let start = (offset as usize).min(total);
        let max_len = (len as usize).clamp(1, MAX_CHUNK_BYTES);
        let end = start.saturating_add(max_len).min(total);
        let encoded = base64::engine::general_purpose::STANDARD.encode(&entry.bytes[start..end]);
        Some(PdfChunkView {
            document_id: document_id.to_owned(),
            offset: u32::try_from(start).ok()?,
            total_bytes: u32::try_from(total).ok()?,
            base64: encoded,
            done: end >= total,
        })
    }

    /// The file name, bytes and remembered place of a document.
    fn save_target(&self, document_id: &str) -> Option<(String, Arc<[u8]>, Option<PathBuf>)> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = state.entries.get(document_id)?;
        Some((
            entry.filename.clone(),
            entry.bytes.clone(),
            entry.save_path.clone(),
        ))
    }

    /// Remembers where the person saved a document, so Save writes there
    /// next time. A private window's document remembers nothing.
    fn remember_save_path(&self, document_id: &str, path: PathBuf) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = state.entries.get_mut(document_id) {
            if !entry.private {
                entry.save_path = Some(path);
            }
        }
    }

    fn close(&self, document_id: &str) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.order.retain(|id| id != document_id);
        state.entries.remove(document_id).is_some()
    }

    fn extract_text(&self, document_id: &str) -> Option<PdfTextExtractView> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = state.entries.get(document_id)?;
        let (text, truncated) = extract_bounded_pdf_text(&entry.bytes, MAX_PDF_TEXT_CHARS);
        Some(PdfTextExtractView {
            document_id: document_id.to_owned(),
            text,
            truncated,
        })
    }
}

fn store() -> &'static PdfStore {
    static STORE: OnceLock<PdfStore> = OnceLock::new();
    STORE.get_or_init(PdfStore::new)
}

/// Most open documents Ask Zephium lists.
#[cfg(feature = "work-product")]
const MAX_ASK_DOCUMENTS: usize = 20;

/// The documents Ask Zephium may see: id and file name of each open PDF that
/// was not opened in a private window, newest first, at most 20.
#[cfg(feature = "work-product")]
pub(crate) fn open_documents() -> Vec<(String, String)> {
    store().open_documents(MAX_ASK_DOCUMENTS)
}

/// Bounded text of one such document from character `from_char`, and whether
/// more follows. `None` for a closed, unknown or private document.
#[cfg(feature = "work-product")]
pub(crate) fn text_of(
    document_id: &str,
    from_char: usize,
    max_chars: usize,
) -> Option<(String, bool)> {
    store().text_range(document_id, from_char, max_chars)
}

/// Validates the `%PDF-` signature and upper size bound.
pub(crate) fn validate_pdf_bytes(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.len() < 5 || bytes.len() > MAX_PDF_BYTES {
        return Err("pdf size out of bounds");
    }
    if !zephium_core::pdf::looks_like_pdf(bytes) {
        return Err("missing %PDF- header");
    }
    Ok(())
}

/// A plain file name ending in `.pdf`: no path separators, controls or
/// reserved characters, at most 128 characters.
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(128)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_owned();
    if cleaned.is_empty() {
        "document.pdf".to_owned()
    } else if cleaned.to_ascii_lowercase().ends_with(".pdf") {
        cleaned
    } else {
        let mut name: String = cleaned.chars().take(124).collect();
        name.push_str(".pdf");
        name
    }
}

/// Extracts bounded visible ASCII/UTF-8 text literals from uncompressed PDF
/// text operators (`(...) Tj` / `[...] TJ`) as untrusted plain text for Work
/// and Ask-AI (`T-290`).
pub(crate) fn extract_bounded_pdf_text(bytes: &[u8], max_chars: usize) -> (String, bool) {
    let mut out = String::new();
    let mut truncated = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            i += 1;
            let mut depth: usize = 1;
            let mut buf = String::new();
            while i < bytes.len() && depth > 0 {
                let b = bytes[i];
                if b == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    match bytes[i] {
                        b'n' => buf.push('\n'),
                        b'r' => buf.push('\r'),
                        b't' => buf.push('\t'),
                        other if (0x20..=0x7e).contains(&other) => buf.push(other as char),
                        _ => {}
                    }
                } else if b == b'(' {
                    depth += 1;
                    buf.push('(');
                } else if b == b')' {
                    depth -= 1;
                    if depth > 0 {
                        buf.push(')');
                    }
                } else if (0x20..=0x7e).contains(&b) {
                    buf.push(b as char);
                }
                i += 1;
            }
            let trimmed = buf.trim();
            if !trimmed.is_empty() {
                if !out.is_empty() {
                    out.push(' ');
                }
                for ch in trimmed.chars() {
                    if out.len() >= max_chars {
                        truncated = true;
                        break;
                    }
                    out.push(ch);
                }
            }
            if truncated {
                break;
            }
        } else {
            i += 1;
        }
    }
    (out, truncated)
}

/// Fork (T-815): asks the person for a PDF on this computer and opens it in
/// a reader tab of the main window. `Ok(false)` when they cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_open_file(
    caller: WebviewWindow,
    app: tauri::AppHandle,
) -> Result<bool, String> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_open_file") {
        return Err("unauthorized".into());
    }
    open_file_in_tab(app).await
}

/// Opens a PDF the person picks in a reader tab: from the reader, the File
/// menu or its key. `Ok(false)` when they cancelled.
pub(crate) async fn open_file_in_tab(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    if crate::shutdown_started(&app) {
        return Err("shutting down".into());
    }
    let dialog = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut builder = dialog.dialog().file().add_filter("PDF", &["pdf"]);
        if let Some(window) = dialog.get_webview_window(crate::MAIN_LABEL) {
            builder = builder.set_parent(&window);
        }
        builder.blocking_pick_file()
    })
    .await
    .map_err(|_| "pdf open task failed".to_owned())?;
    let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
        return Ok(false);
    };
    let (name, bytes) = tauri::async_runtime::spawn_blocking(move || read_local_pdf(&path))
        .await
        .map_err(|_| "pdf open task failed".to_owned())??;
    let Some(shell) = app.try_state::<crate::Handle>() else {
        return Err("browser unavailable".into());
    };
    if shell.dispatch(zephium_app::Command::OpenPdf { name, bytes }) {
        Ok(true)
    } else {
        Err("browser unavailable".into())
    }
}

/// The file name and bytes of a local PDF, refused before reading when it is
/// empty or larger than [`MAX_PDF_BYTES`], and after when it is no PDF.
fn read_local_pdf(path: &std::path::Path) -> Result<(String, zephium_core::pdf::PdfBytes), String> {
    let meta = fs::metadata(path).map_err(|_| "failed to read file metadata".to_owned())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_PDF_BYTES as u64 {
        return Err("pdf size out of bounds".into());
    }
    let bytes = fs::read(path).map_err(|_| "failed to read pdf".to_owned())?;
    let bytes = zephium_core::pdf::PdfBytes::new(bytes).ok_or_else(|| "not a pdf".to_owned())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(safe_file_name)
        .unwrap_or_else(|| "document.pdf".to_owned());
    Ok((name, bytes))
}

/// Fork (T-812, T-815): the PDF the reader shows for a tab of the focused
/// window, registered here so the reader can read it in bounded chunks and
/// save it. Each call registers it afresh; the reader closes what it opened.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_tab_document(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    tab: String,
) -> Option<PdfDocumentMetaView> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_tab_document")
        || crate::shutdown_started(&app)
        || tab.len() > 64
    {
        return None;
    }
    let id = zephium_core::ids::ItemId::parse(&tab)?;
    let (send, receive) = tokio::sync::oneshot::channel();
    let shell = app.state::<crate::Handle>().inner().clone();
    if !shell.dispatch(zephium_app::Command::PdfDocument {
        id,
        done: zephium_app::PdfCompletion::new(move |document| {
            let _ = send.send(document);
        }),
    }) {
        return None;
    }
    let document = tokio::time::timeout(std::time::Duration::from_secs(8), receive)
        .await
        .ok()?
        .ok()??;
    store()
        .insert(
            document.name.clone(),
            document.bytes.shared(),
            document.private,
        )
        .ok()
}

#[tauri::command]
#[specta::specta]
pub(crate) fn pdf_read_chunk(
    caller: WebviewWindow,
    document_id: String,
    offset: u32,
    len: u32,
) -> Option<PdfChunkView> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_read_chunk") {
        return None;
    }
    store().read_chunk(&document_id, offset, len)
}

/// Saves a document where the person last chose for it, asking where the
/// first time. `Ok(false)` when they cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_save(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    document_id: String,
) -> Result<bool, String> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_save") {
        return Err("unauthorized".into());
    }
    save_document(app, document_id, false).await
}

/// Saves a copy of a document where the person chooses. `Ok(false)` when
/// they cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_save_as(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    document_id: String,
) -> Result<bool, String> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_save_as") {
        return Err("unauthorized".into());
    }
    save_document(app, document_id, true).await
}

/// Writes the bytes this store holds for `document_id`, never bytes sent by
/// the page, to the place the person picks in the system dialog (or, for
/// Save, the place they picked before). The folder they choose is the one
/// written to: no download prompt or default folder intervenes.
async fn save_document(
    app: tauri::AppHandle,
    document_id: String,
    ask: bool,
) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some((filename, bytes, remembered)) = store().save_target(&document_id) else {
        return Err("unknown pdf document".into());
    };
    let target = match remembered.filter(|_| !ask) {
        Some(path) => path,
        None => {
            let dialog = app.clone();
            let picked = tauri::async_runtime::spawn_blocking(move || {
                let mut builder = dialog
                    .dialog()
                    .file()
                    .add_filter("PDF", &["pdf"])
                    .set_file_name(&filename);
                if let Some(window) = dialog.get_webview_window(crate::MAIN_LABEL) {
                    builder = builder.set_parent(&window);
                }
                builder.blocking_save_file()
            })
            .await
            .map_err(|_| "pdf save task failed".to_owned())?;
            match picked.and_then(|picked| picked.into_path().ok()) {
                Some(path) => path,
                None => return Ok(false),
            }
        }
    };
    let written = target.clone();
    tauri::async_runtime::spawn_blocking(move || fs::write(&written, &bytes[..]))
        .await
        .map_err(|_| "pdf save task failed".to_owned())?
        .map_err(|_| "failed to write pdf".to_owned())?;
    store().remember_save_path(&document_id, target);
    Ok(true)
}

#[tauri::command]
#[specta::specta]
pub(crate) fn pdf_close(caller: WebviewWindow, document_id: String) -> bool {
    if !authorize(&caller, CallerPolicy::Main, "pdf_close") {
        return false;
    }
    store().close(&document_id)
}

#[tauri::command]
#[specta::specta]
pub(crate) fn pdf_extract_text(
    caller: WebviewWindow,
    document_id: String,
) -> Option<PdfTextExtractView> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_extract_text") {
        return None;
    }
    store().extract_text(&document_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_pdf_header_and_size_bounds() {
        assert!(validate_pdf_bytes(b"%PDF-1.7\n").is_ok());
        assert!(validate_pdf_bytes(b"not a pdf").is_err());
        assert!(validate_pdf_bytes(b"").is_err());
    }

    #[test]
    fn store_reads_bounded_chunks_and_evicts_oldest() {
        let store = PdfStore::new();
        let meta = store
            .insert(
                "sample.pdf".into(),
                Arc::from(b"%PDF-1.7\n(Hello World) Tj".to_vec()),
                false,
            )
            .unwrap();
        let chunk = store.read_chunk(&meta.document_id, 0, 8).unwrap();
        assert!(!chunk.done);
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(chunk.base64.as_bytes())
            .unwrap();
        assert_eq!(decoded, b"%PDF-1.7");

        let extracted = store.extract_text(&meta.document_id).unwrap();
        assert_eq!(extracted.text, "Hello World");
        assert!(!extracted.truncated);
        assert!(store.close(&meta.document_id));
    }

    fn pdf_with(text: &str) -> Arc<[u8]> {
        Arc::from(format!("%PDF-1.7\n({text}) Tj").into_bytes())
    }

    #[test]
    fn a_private_document_is_not_listed_and_not_readable() {
        let store = PdfStore::new();
        let open = store
            .insert("open.pdf".into(), pdf_with("visible"), false)
            .unwrap();
        let private = store
            .insert("secret.pdf".into(), pdf_with("hidden"), true)
            .unwrap();
        let listed = store.open_documents(20);
        assert_eq!(
            listed,
            vec![(open.document_id.clone(), "open.pdf".to_owned())]
        );
        assert_eq!(
            store.text_range(&open.document_id, 0, 100),
            Some(("visible".to_owned(), false))
        );
        assert_eq!(store.text_range(&private.document_id, 0, 100), None);
        // The reader itself still holds the private document.
        assert!(store.read_chunk(&private.document_id, 0, 8).is_some());
    }

    #[test]
    fn the_list_is_newest_first_capped_and_holds_no_path() {
        let store = PdfStore::new();
        let mut ids = Vec::new();
        for n in 0..MAX_OPEN_PDFS {
            let meta = store
                .insert(
                    format!("C:\\Users\\someone\\doc{n}.pdf"),
                    pdf_with("x"),
                    false,
                )
                .unwrap();
            ids.push(meta.document_id);
        }
        let listed = store.open_documents(20);
        assert_eq!(listed.len(), MAX_OPEN_PDFS);
        assert_eq!(listed[0].0, *ids.last().unwrap());
        assert!(listed.iter().all(|(_, name)| !name.contains('\\')));
        assert_eq!(store.open_documents(3).len(), 3);
        assert!(store.open_documents(0).is_empty());
    }

    #[test]
    fn an_extraction_is_capped_at_max_chars_and_continues_from_a_character() {
        let store = PdfStore::new();
        let meta = store
            .insert("t.pdf".into(), pdf_with(&"a".repeat(100)), false)
            .unwrap();
        let (first, more) = store.text_range(&meta.document_id, 0, 30).unwrap();
        assert_eq!((first.len(), more), (30, true));
        let (last, more) = store.text_range(&meta.document_id, 90, 30).unwrap();
        assert_eq!((last.len(), more), (10, false));
        let (none, more) = store.text_range(&meta.document_id, 500, 30).unwrap();
        assert_eq!((none.as_str(), more), ("", false));
    }

    #[test]
    fn a_closed_document_is_not_found() {
        let store = PdfStore::new();
        let meta = store
            .insert("t.pdf".into(), pdf_with("hello"), false)
            .unwrap();
        assert!(store.close(&meta.document_id));
        assert_eq!(store.text_range(&meta.document_id, 0, 10), None);
        assert!(store.open_documents(20).is_empty());
        assert_eq!(store.text_range("pdf-999", 0, 10), None);
    }

    #[test]
    fn refuses_non_pdf_oversize_and_malformed_payloads() {
        let store = PdfStore::new();
        assert!(store
            .insert("a.pdf".into(), Arc::from(b"<html>".to_vec()), false)
            .is_err());
        assert!(store
            .insert("a.pdf".into(), Arc::from(Vec::new()), false)
            .is_err());
        let mut huge = b"%PDF-1.7\n".to_vec();
        huge.resize(MAX_PDF_BYTES + 1, b'0');
        assert!(validate_pdf_bytes(&huge).is_err());
        assert!(store.read_chunk("pdf-unknown", 0, 8).is_none());
        assert!(store.save_target("pdf-unknown").is_none());
    }

    #[test]
    fn file_names_are_plain_pdf_names() {
        assert_eq!(safe_file_name("..\\..\\evil"), "evil.pdf");
        assert_eq!(safe_file_name("C:\\x\\Report.PDF"), "CxReport.PDF");
        assert_eq!(safe_file_name("a/b:c?.pdf"), "abc.pdf");
        assert_eq!(safe_file_name("   "), "document.pdf");
        assert_eq!(
            safe_file_name("x".repeat(400).as_str()).chars().count(),
            128
        );
    }

    #[test]
    fn save_remembers_the_chosen_place_but_not_for_a_private_document() {
        let store = PdfStore::new();
        let open = store.insert("o.pdf".into(), pdf_with("o"), false).unwrap();
        let private = store.insert("p.pdf".into(), pdf_with("p"), true).unwrap();
        assert!(private.private && !open.private);
        store.remember_save_path(&open.document_id, PathBuf::from("D:/chosen/o.pdf"));
        store.remember_save_path(&private.document_id, PathBuf::from("D:/chosen/p.pdf"));
        let (name, bytes, path) = store.save_target(&open.document_id).unwrap();
        assert_eq!(name, "o.pdf");
        assert_eq!(&bytes[..], &pdf_with("o")[..]);
        assert_eq!(path, Some(PathBuf::from("D:/chosen/o.pdf")));
        assert_eq!(store.save_target(&private.document_id).unwrap().2, None);
    }

    #[test]
    fn text_extraction_enforces_character_bound() {
        let payload = format!("%PDF-1.7\n({}) Tj", "a".repeat(200));
        let (text, truncated) = extract_bounded_pdf_text(payload.as_bytes(), 50);
        assert_eq!(text.len(), 50);
        assert!(truncated);
    }
}
