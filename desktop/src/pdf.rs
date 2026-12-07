//! Bounded local-only PDF host store and privileged IPC (`T-257` / `T-284` / `T-290`).
//!
//! Security model (`docs/fork-pdf-reader.md`):
//! - Only `CallerPolicy::Main` chrome may invoke these commands.
//! - Arbitrary filesystem paths from JS are never accepted: opening and Save As
//!   always go through `rfd` native dialogs.
//! - Every PDF payload is validated for the `%PDF-` header and capped at
//!   [`MAX_PDF_BYTES`].
//! - Plain-text extraction for Work / Ask-AI is strictly bounded and treated as
//!   untrusted data.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::WebviewWindow;

use crate::{authorize, CallerPolicy};

/// Maximum accepted PDF file size (64 MiB).
pub const MAX_PDF_BYTES: usize = 64 * 1024 * 1024;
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
    pub can_save_in_place: bool,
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
    bytes: Vec<u8>,
    source_path: Option<PathBuf>,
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
        bytes: Vec<u8>,
        source_path: Option<PathBuf>,
        private: bool,
    ) -> Result<PdfDocumentMetaView, &'static str> {
        validate_pdf_bytes(&bytes)?;
        let id = format!("pdf-{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let byte_len = u32::try_from(bytes.len()).map_err(|_| "pdf too large")?;
        let can_save_in_place = source_path.is_some();
        let meta = PdfDocumentMetaView {
            document_id: id.clone(),
            filename: filename.clone(),
            byte_len,
            can_save_in_place,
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
                source_path,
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

    fn source_path(&self, document_id: &str) -> Option<(String, Option<PathBuf>)> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let entry = state.entries.get(document_id)?;
        Some((entry.filename.clone(), entry.source_path.clone()))
    }

    fn update_bytes(&self, document_id: &str, bytes: Vec<u8>) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(entry) = state.entries.get_mut(document_id) {
            entry.bytes = bytes;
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

/// Validates `%PDF-` header and upper size bound.
pub(crate) fn validate_pdf_bytes(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.len() < 5 || bytes.len() > MAX_PDF_BYTES {
        return Err("pdf size out of bounds");
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err("missing %PDF- header");
    }
    Ok(())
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

#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_open_dialog(
    caller: WebviewWindow,
) -> Result<Option<PdfDocumentMetaView>, String> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_open_dialog") {
        return Err("unauthorized".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PDF documents", &["pdf"])
            .pick_file()
        else {
            return Ok(None);
        };
        let meta = fs::metadata(&path).map_err(|_| "failed to read file metadata".to_owned())?;
        if meta.len() == 0 || meta.len() > MAX_PDF_BYTES as u64 {
            return Err("pdf size out of bounds".into());
        }
        let bytes = fs::read(&path).map_err(|_| "failed to read pdf".to_owned())?;
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("document.pdf")
            .to_owned();
        store()
            .insert(
                filename,
                bytes,
                Some(path),
                crate::private_window::private_in_front(),
            )
            .map(Some)
            .map_err(str::to_owned)
    })
    .await
    .map_err(|_| "pdf open task failed".to_owned())?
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

#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_save(
    caller: WebviewWindow,
    document_id: String,
    base64_bytes: String,
) -> Result<bool, String> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_save") {
        return Err("unauthorized".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64_bytes.as_bytes())
            .map_err(|_| "invalid base64 payload".to_owned())?;
        validate_pdf_bytes(&bytes).map_err(str::to_owned)?;
        let Some((filename, source_path)) = store().source_path(&document_id) else {
            return Err("unknown pdf document".into());
        };
        let target = match source_path {
            Some(path) => path,
            None => match rfd::FileDialog::new()
                .set_file_name(&filename)
                .add_filter("PDF documents", &["pdf"])
                .save_file()
            {
                Some(path) => path,
                None => return Ok(false),
            },
        };
        fs::write(&target, &bytes).map_err(|_| "failed to write pdf".to_owned())?;
        store().update_bytes(&document_id, bytes);
        Ok(true)
    })
    .await
    .map_err(|_| "pdf save task failed".to_owned())?
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn pdf_save_as(
    caller: WebviewWindow,
    filename: String,
    base64_bytes: String,
) -> Result<bool, String> {
    if !authorize(&caller, CallerPolicy::Main, "pdf_save_as") {
        return Err("unauthorized".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64_bytes.as_bytes())
            .map_err(|_| "invalid base64 payload".to_owned())?;
        validate_pdf_bytes(&bytes).map_err(str::to_owned)?;
        let safe_name = filename
            .chars()
            .filter(|c| !matches!(c, '/' | '\\' | '\0'))
            .take(128)
            .collect::<String>();
        let default_name = if safe_name.is_empty() {
            "document.pdf".to_owned()
        } else {
            safe_name
        };
        let Some(target) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("PDF documents", &["pdf"])
            .save_file()
        else {
            return Ok(false);
        };
        fs::write(&target, &bytes).map_err(|_| "failed to write pdf".to_owned())?;
        Ok(true)
    })
    .await
    .map_err(|_| "pdf save-as task failed".to_owned())?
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
                b"%PDF-1.7\n(Hello World) Tj".to_vec(),
                None,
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

    fn pdf_with(text: &str) -> Vec<u8> {
        format!("%PDF-1.7\n({text}) Tj").into_bytes()
    }

    #[test]
    fn a_private_document_is_not_listed_and_not_readable() {
        let store = PdfStore::new();
        let open = store
            .insert("open.pdf".into(), pdf_with("visible"), None, false)
            .unwrap();
        let private = store
            .insert("secret.pdf".into(), pdf_with("hidden"), None, true)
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
                    format!("doc{n}.pdf"),
                    pdf_with("x"),
                    Some(PathBuf::from(format!("C:\\Users\\someone\\doc{n}.pdf"))),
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
            .insert("t.pdf".into(), pdf_with(&"a".repeat(100)), None, false)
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
            .insert("t.pdf".into(), pdf_with("hello"), None, false)
            .unwrap();
        assert!(store.close(&meta.document_id));
        assert_eq!(store.text_range(&meta.document_id, 0, 10), None);
        assert!(store.open_documents(20).is_empty());
        assert_eq!(store.text_range("pdf-999", 0, 10), None);
    }

    #[test]
    fn text_extraction_enforces_character_bound() {
        let payload = format!("%PDF-1.7\n({}) Tj", "a".repeat(200));
        let (text, truncated) = extract_bounded_pdf_text(payload.as_bytes(), 50);
        assert_eq!(text.len(), 50);
        assert!(truncated);
    }
}
