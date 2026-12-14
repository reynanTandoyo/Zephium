use crate::{authorize, shutdown_started, CallerPolicy};
use base64::Engine as _;
use tauri::WebviewWindow;
use tokio::sync::Semaphore;
use zephium_ipc::ScreenshotSaveOutcomeView;

const MAX_SCREENSHOT_PNG_BYTES: usize = 24 * 1024 * 1024;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

static ADMISSION: Semaphore = Semaphore::const_new(1);

#[tauri::command]
#[specta::specta]
pub(crate) async fn save_screenshot(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    png_base64: String,
) -> ScreenshotSaveOutcomeView {
    use tauri_plugin_dialog::DialogExt;

    if !authorize(&caller, CallerPolicy::Main, "save_screenshot") || shutdown_started(&app) {
        return ScreenshotSaveOutcomeView::Failed;
    }
    let Ok(_permit) = ADMISSION.try_acquire() else {
        return ScreenshotSaveOutcomeView::Failed;
    };
    let Some(bytes) = decode_and_validate_png(&png_base64) else {
        eprintln!("screenshot: save rejected invalid png");
        return ScreenshotSaveOutcomeView::Failed;
    };
    let byte_len = bytes.len();
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name("screenshot.png")
            .add_filter("PNG image", &["png"])
            .blocking_save_file()
    })
    .await
    .ok()
    .flatten();
    let Some(path) = picked.and_then(|picked| picked.into_path().ok()) else {
        eprintln!("screenshot: save cancelled bytes={byte_len}");
        return ScreenshotSaveOutcomeView::Cancelled;
    };
    match tokio::task::spawn_blocking(move || write_png_atomic(&path, &bytes)).await {
        Ok(Ok(())) => {
            eprintln!("screenshot: saved bytes={byte_len}");
            ScreenshotSaveOutcomeView::Saved
        }
        _ => {
            eprintln!("screenshot: save write failed bytes={byte_len}");
            ScreenshotSaveOutcomeView::Failed
        }
    }
}

fn decode_and_validate_png(png_base64: &str) -> Option<Vec<u8>> {
    let stripped = png_base64
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64);
    let max_b64 = (MAX_SCREENSHOT_PNG_BYTES / 3 + 2) * 4;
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

    #[test]
    fn write_png_atomic_writes_exact_bytes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("shot.png");
        let payload = b"\x89PNG\r\n\x1a\nhello";
        write_png_atomic(&target, payload).expect("write");
        assert_eq!(std::fs::read(&target).expect("read"), payload);
    }
}
