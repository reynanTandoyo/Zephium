use crate::{authorize, shutdown_started, CallerPolicy};
use base64::Engine as _;
use std::sync::{Mutex, PoisonError};
use tauri::WebviewWindow;
use tokio::sync::Semaphore;
use zephium_ipc::ScreenshotSaveOutcomeView;

const MAX_SCREENSHOT_PNG_BYTES: usize = 24 * 1024 * 1024;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

static ADMISSION: Semaphore = Semaphore::const_new(1);

/// The webview host refuses any command message above 64 KiB without answering
/// (`CUSTOM_PROTOCOL_BODY_LIMIT` and `IPC_PAYLOAD_LIMIT` in the wry fork), so a
/// whole screenshot cannot cross in one call: the invoke just never settled
/// (T-1132). The frame sends the PNG as a run of small messages through this
/// same command, each shaped `zsc1:<id>:<index>:<total>:<base64 piece>`.
const CHUNK_PREFIX: &str = "zsc1:";
/// The most base64 text one piece may carry; the frame sends 32 KiB pieces.
const MAX_CHUNK_CHARS: usize = 48 * 1024;
const MAX_CHUNKS: usize = 2048;
const MAX_UPLOAD_ID_CHARS: usize = 32;

/// The piece run being received. A piece with index 0 replaces it.
static UPLOAD: Mutex<Option<Upload>> = Mutex::new(None);

struct Upload {
    id: String,
    total: usize,
    next: usize,
    base64: String,
}

#[derive(Debug, PartialEq, Eq)]
enum ChunkStep {
    /// The piece was kept; more are expected.
    Accepted { first: bool, total: usize },
    /// The last piece arrived: the whole base64 text.
    Complete(String),
    /// Malformed, out of order or too large; the run was dropped.
    Rejected,
}

fn max_base64_chars() -> usize {
    (MAX_SCREENSHOT_PNG_BYTES / 3 + 2) * 4
}

/// Takes one piece of an upload. Pure on its slot so tests can drive it.
fn accept_chunk(slot: &mut Option<Upload>, message: &str) -> ChunkStep {
    let Some(rest) = message.strip_prefix(CHUNK_PREFIX) else {
        return ChunkStep::Rejected;
    };
    let mut parts = rest.splitn(4, ':');
    let (Some(id), Some(index), Some(total), Some(data)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        *slot = None;
        return ChunkStep::Rejected;
    };
    let (Ok(index), Ok(total)) = (index.parse::<usize>(), total.parse::<usize>()) else {
        *slot = None;
        return ChunkStep::Rejected;
    };
    if id.is_empty()
        || id.len() > MAX_UPLOAD_ID_CHARS
        || !id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        || total == 0
        || total > MAX_CHUNKS
        || index >= total
        || data.len() > MAX_CHUNK_CHARS
    {
        *slot = None;
        return ChunkStep::Rejected;
    }
    if index == 0 {
        *slot = Some(Upload {
            id: id.to_owned(),
            total,
            next: 0,
            base64: String::new(),
        });
    }
    let Some(upload) = slot.as_mut() else {
        return ChunkStep::Rejected;
    };
    if upload.id != id
        || upload.total != total
        || upload.next != index
        || upload.base64.len() + data.len() > max_base64_chars()
    {
        *slot = None;
        return ChunkStep::Rejected;
    }
    upload.base64.push_str(data);
    upload.next += 1;
    if upload.next == upload.total {
        return match slot.take() {
            Some(done) => ChunkStep::Complete(done.base64),
            None => ChunkStep::Rejected,
        };
    }
    ChunkStep::Accepted {
        first: index == 0,
        total,
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn save_screenshot(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    png_base64: String,
) -> ScreenshotSaveOutcomeView {
    if !authorize(&caller, CallerPolicy::Main, "save_screenshot") || shutdown_started(&app) {
        return ScreenshotSaveOutcomeView::Failed;
    }
    let png_base64 = if png_base64.starts_with(CHUNK_PREFIX) {
        let step = {
            let mut slot = UPLOAD.lock().unwrap_or_else(PoisonError::into_inner);
            accept_chunk(&mut slot, &png_base64)
        };
        match step {
            // Nothing is saved yet: the frame keeps sending pieces.
            ChunkStep::Accepted { first, total } => {
                if first {
                    crate::write_diagnostic(format_args!(
                        "screenshot: upload started chunks={total}"
                    ));
                }
                return ScreenshotSaveOutcomeView::Cancelled;
            }
            ChunkStep::Rejected => {
                crate::write_diagnostic(format_args!("screenshot: upload rejected"));
                return ScreenshotSaveOutcomeView::Failed;
            }
            ChunkStep::Complete(whole) => {
                crate::write_diagnostic(format_args!(
                    "screenshot: upload complete chars={}",
                    whole.len()
                ));
                whole
            }
        }
    } else {
        crate::write_diagnostic(format_args!(
            "screenshot: single message chars={}",
            png_base64.len()
        ));
        png_base64
    };
    let Ok(_permit) = ADMISSION.try_acquire() else {
        crate::write_diagnostic(format_args!("screenshot: save busy"));
        return ScreenshotSaveOutcomeView::Failed;
    };
    let Some(bytes) = decode_and_validate_png(&png_base64) else {
        crate::write_diagnostic(format_args!("screenshot: save rejected invalid png"));
        return ScreenshotSaveOutcomeView::Failed;
    };
    let byte_len = bytes.len();
    crate::write_diagnostic(format_args!("screenshot: dialog opening bytes={byte_len}"));
    let picked = tokio::task::spawn_blocking(move || pick_save_path(&app, &caller)).await;
    let path = match picked {
        Ok(Some(path)) => path,
        Ok(None) => {
            crate::write_diagnostic(format_args!("screenshot: save cancelled bytes={byte_len}"));
            return ScreenshotSaveOutcomeView::Cancelled;
        }
        Err(_) => {
            crate::write_diagnostic(format_args!(
                "screenshot: save dialog failed bytes={byte_len}"
            ));
            return ScreenshotSaveOutcomeView::Failed;
        }
    };
    match tokio::task::spawn_blocking(move || write_png_atomic(&path, &bytes)).await {
        Ok(Ok(())) => {
            crate::write_diagnostic(format_args!("screenshot: saved bytes={byte_len}"));
            ScreenshotSaveOutcomeView::Saved
        }
        _ => {
            crate::write_diagnostic(format_args!(
                "screenshot: save write failed bytes={byte_len}"
            ));
            ScreenshotSaveOutcomeView::Failed
        }
    }
}

/// Shows the save dialog over the main window and waits for the answer.
///
/// On Windows the system dialog is opened directly on this blocking thread:
/// the dialog plugin first hands the dialog to the main thread and waits for a
/// callback, and in the installed app that wait never ended (no dialog window
/// appeared, T-1126). The main window is the owner, so the dialog stays above
/// Zephium.
#[cfg(windows)]
fn pick_save_path(_app: &tauri::AppHandle, window: &WebviewWindow) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_parent(window)
        .set_file_name("screenshot.png")
        .add_filter("PNG image", &["png"])
        .save_file()
}

#[cfg(not(windows))]
fn pick_save_path(app: &tauri::AppHandle, window: &WebviewWindow) -> Option<std::path::PathBuf> {
    use tauri_plugin_dialog::DialogExt;

    app.dialog()
        .file()
        .set_parent(window)
        .set_file_name("screenshot.png")
        .add_filter("PNG image", &["png"])
        .blocking_save_file()
        .and_then(|picked| picked.into_path().ok())
}

fn decode_and_validate_png(png_base64: &str) -> Option<Vec<u8>> {
    let stripped = png_base64
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64);
    let max_b64 = max_base64_chars();
    if stripped.is_empty() || stripped.len() > max_b64 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(stripped)
        .ok()?;
    if bytes.len() < PNG_MAGIC.len()
        || bytes.len() > MAX_SCREENSHOT_PNG_BYTES
        || !bytes.starts_with(PNG_MAGIC)
    {
        return None;
    }
    Some(bytes)
}

fn write_png_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("missing screenshot directory"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_and_validate_png_accepts_valid_and_rejects_bad_input() {
        let mut raw = Vec::from(*PNG_MAGIC);
        raw.extend_from_slice(&[1, 2, 3, 4]);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&raw);
        assert_eq!(decode_and_validate_png(&b64), Some(raw.clone()));
        assert_eq!(
            decode_and_validate_png(&format!("data:image/png;base64,{b64}")),
            Some(raw)
        );
        assert!(decode_and_validate_png("").is_none());
        assert!(decode_and_validate_png("not-base64!!!").is_none());
        let bad = base64::engine::general_purpose::STANDARD.encode(b"not a png file");
        assert!(decode_and_validate_png(&bad).is_none());
    }

    fn piece(id: &str, index: usize, total: usize, data: &str) -> String {
        format!("{CHUNK_PREFIX}{id}:{index}:{total}:{data}")
    }

    #[test]
    fn chunks_assemble_in_order() {
        let mut slot = None;
        assert_eq!(
            accept_chunk(&mut slot, &piece("ab12", 0, 3, "AAAA")),
            ChunkStep::Accepted {
                first: true,
                total: 3
            }
        );
        assert_eq!(
            accept_chunk(&mut slot, &piece("ab12", 1, 3, "BB+/")),
            ChunkStep::Accepted {
                first: false,
                total: 3
            }
        );
        assert_eq!(
            accept_chunk(&mut slot, &piece("ab12", 2, 3, "CC==")),
            ChunkStep::Complete("AAAABB+/CC==".to_owned())
        );
        assert!(slot.is_none());
    }

    #[test]
    fn a_single_piece_run_completes_at_once() {
        let mut slot = None;
        assert_eq!(
            accept_chunk(&mut slot, &piece("x", 0, 1, "QQ==")),
            ChunkStep::Complete("QQ==".to_owned())
        );
    }

    #[test]
    fn chunks_out_of_order_or_foreign_are_refused_and_drop_the_run() {
        let mut slot = None;
        accept_chunk(&mut slot, &piece("one", 0, 3, "AAAA"));
        // Skipped piece.
        assert_eq!(
            accept_chunk(&mut slot, &piece("one", 2, 3, "CCCC")),
            ChunkStep::Rejected
        );
        assert!(slot.is_none());

        accept_chunk(&mut slot, &piece("one", 0, 3, "AAAA"));
        // Another run's piece.
        assert_eq!(
            accept_chunk(&mut slot, &piece("two", 1, 3, "BBBB")),
            ChunkStep::Rejected
        );
        assert!(slot.is_none());

        // A run that never started.
        assert_eq!(
            accept_chunk(&mut slot, &piece("one", 1, 3, "BBBB")),
            ChunkStep::Rejected
        );

        // A new first piece replaces a half-received run.
        accept_chunk(&mut slot, &piece("one", 0, 3, "AAAA"));
        assert_eq!(
            accept_chunk(&mut slot, &piece("two", 0, 2, "DDDD")),
            ChunkStep::Accepted {
                first: true,
                total: 2
            }
        );
    }

    #[test]
    fn malformed_chunks_are_refused() {
        let mut slot = None;
        let oversized = "A".repeat(MAX_CHUNK_CHARS + 1);
        for bad in [
            "zsc1:".to_owned(),
            "zsc1:id:0:1".to_owned(),
            "zsc1:id:x:1:AA".to_owned(),
            "zsc1:id:0:0:AA".to_owned(),
            "zsc1:id:1:1:AA".to_owned(),
            format!("zsc1:id:0:{}:AA", MAX_CHUNKS + 1),
            "zsc1:bad id:0:1:AA".to_owned(),
            "zsc1::0:1:AA".to_owned(),
            piece("id", 0, 1, &oversized),
            "not a piece".to_owned(),
        ] {
            assert_eq!(accept_chunk(&mut slot, &bad), ChunkStep::Rejected, "{bad}");
            assert!(slot.is_none());
        }
    }

    #[test]
    fn write_png_atomic_writes_exact_bytes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("shot.png");
        let payload = b"\x89PNG\r\n\x1a\nhello";
        write_png_atomic(&target, payload).expect("write");
        assert_eq!(std::fs::read(&target).expect("read"), payload);
    }
}
