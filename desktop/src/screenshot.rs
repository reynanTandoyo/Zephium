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

#[cfg(feature = "work-product")]
mod for_tools {
    use super::*;
    use tauri::Manager as _;
    use tokio::sync::oneshot;
    use zephium_core::ids::{ItemId, ProfileId};
    use zephium_core::ports::engine::{Engine as _, NativeDispatch};
    use zephium_ipc::{ItemsState, ScreenshotCapturedView, ScreenshotModeView, TabView};

    /// Longest wait for the engine's picture; a full page takes up to 20 s.
    const CAPTURE_WAIT: std::time::Duration = std::time::Duration::from_secs(25);
    /// Most files with one name before a save gives up.
    const MAX_NAMES: u32 = 100;

    /// The web page in front of the focused window.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct FrontPage {
        pub(crate) profile: ProfileId,
        pub(crate) tab: String,
        /// The address has no site, or its site is a sensitive one (a bank,
        /// a payment or a password manager): no model may read its text.
        pub(crate) sensitive: bool,
    }

    /// What the last sidebar projection put in front. The tab's own updates
    /// keep `page` current: a page that loads in the tab already in front
    /// brings no new sidebar projection.
    #[derive(Debug, Default)]
    pub(super) struct Front {
        /// `None` for a private window.
        profile: Option<ProfileId>,
        active: Option<String>,
        pub(super) page: Option<FrontPage>,
    }

    impl Front {
        pub(super) fn items(&mut self, state: &ItemsState) {
            self.profile = state
                .profile
                .as_ref()
                .filter(|profile| profile.kind != zephium_ipc::ProfileKindView::Incognito)
                .and_then(|profile| ProfileId::parse(&profile.id));
            self.active.clone_from(&state.active);
            self.page = state
                .tabs
                .iter()
                .find(|tab| Some(&tab.id) == state.active.as_ref())
                .and_then(|tab| page_of(self.profile?, tab));
        }

        /// One tab's update; only the tab in front matters.
        pub(super) fn tab(&mut self, tab: &TabView) {
            if self.active.as_ref() == Some(&tab.id) {
                self.page = self.profile.and_then(|profile| page_of(profile, tab));
            }
        }
    }

    static FRONT: Mutex<Front> = Mutex::new(Front {
        profile: None,
        active: None,
        page: None,
    });
    /// Who waits for a picture: whether a full page, and where it goes.
    type Waiter = (bool, oneshot::Sender<Option<String>>);
    static WAITER: Mutex<Option<Waiter>> = Mutex::new(None);

    /// `None` for Zephium's own pages and for a tab with no web address yet.
    fn page_of(profile: ProfileId, tab: &TabView) -> Option<FrontPage> {
        let url = tab.url.as_deref()?;
        let web = tab.content == zephium_ipc::TabContentView::Web
            && (url.starts_with("http://") || url.starts_with("https://"));
        let sensitive = zephium_app::work_sites::site_of(url)
            .is_none_or(|site| zephium_app::work_sites::is_sensitive(&site));
        web.then(|| FrontPage {
            profile,
            tab: tab.id.clone(),
            sensitive,
        })
    }

    /// Follows each sidebar projection.
    pub(crate) fn observe_front(state: &ItemsState) {
        FRONT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .items(state);
    }

    /// Follows each tab's own update.
    pub(crate) fn observe_front_tab(tab: &TabView) {
        FRONT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tab(tab);
    }

    pub(crate) fn front_page() -> Option<FrontPage> {
        FRONT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .page
            .clone()
    }

    /// Takes the engine's picture when a tool waits for it; the interface then
    /// never sees it.
    pub(crate) fn claimed(capture: &ScreenshotCapturedView) -> bool {
        let full = capture.mode == ScreenshotModeView::Full;
        let mut slot = WAITER.lock().unwrap_or_else(PoisonError::into_inner);
        if !slot
            .as_ref()
            .is_some_and(|(wanted, to)| *wanted == full && !to.is_closed())
        {
            return false;
        }
        if let Some((_, to)) = slot.take() {
            let _ = to.send(capture.png_base64.clone());
        }
        true
    }

    /// Takes a picture of `tab` and saves it to Downloads; answers the file's
    /// name. `None` when any step failed.
    pub(crate) async fn save_to_downloads(
        app: &tauri::AppHandle,
        tab: &str,
        full: bool,
    ) -> Option<String> {
        let _permit = ADMISSION.try_acquire().ok()?;
        let engine = crate::page_assist::engine()?;
        let item = ItemId::parse(tab)?;
        let folder = app.path().download_dir().ok()?;
        let (sender, receiver) = oneshot::channel();
        *WAITER.lock().unwrap_or_else(PoisonError::into_inner) = Some((full, sender));
        let dispatch = if full {
            engine.capture_full_page(item)
        } else {
            engine.capture(item)
        };
        if !matches!(dispatch, NativeDispatch::Scheduled) {
            *WAITER.lock().unwrap_or_else(PoisonError::into_inner) = None;
            crate::write_diagnostic(format_args!("screenshot: tool capture not scheduled"));
            return None;
        }
        let png = tokio::time::timeout(CAPTURE_WAIT, receiver).await;
        let Some(bytes) = png
            .ok()
            .and_then(Result::ok)
            .flatten()
            .and_then(|text| decode_and_validate_png(&text))
        else {
            crate::write_diagnostic(format_args!("screenshot: tool capture failed full={full}"));
            return None;
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |age| age.as_secs());
        let saved =
            tokio::task::spawn_blocking(move || write_new_png(&folder, stamp, &bytes)).await;
        let name = saved.ok().and_then(Result::ok);
        crate::write_diagnostic(format_args!(
            "screenshot: tool save full={full} ok={}",
            name.is_some()
        ));
        name
    }

    /// Writes `bytes` under a new name; never over a file that is there.
    pub(super) fn write_new_png(
        folder: &std::path::Path,
        stamp: u64,
        bytes: &[u8],
    ) -> std::io::Result<String> {
        use std::io::Write;

        for number in 1..=MAX_NAMES {
            let name = if number == 1 {
                format!("screenshot-{stamp}.png")
            } else {
                format!("screenshot-{stamp}-{number}.png")
            };
            let mut file = tempfile::NamedTempFile::new_in(folder)?;
            file.write_all(bytes)?;
            file.as_file().sync_all()?;
            match file.persist_noclobber(folder.join(&name)) {
                Ok(_) => return Ok(name),
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.error),
            }
        }
        Err(std::io::Error::other("no free screenshot name"))
    }
}

#[cfg(feature = "work-product")]
pub(crate) use for_tools::{
    claimed, front_page, observe_front, observe_front_tab, save_to_downloads, FrontPage,
};

#[cfg(not(feature = "work-product"))]
pub(crate) fn claimed(_: &zephium_ipc::ScreenshotCapturedView) -> bool {
    false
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

    #[cfg(feature = "work-product")]
    #[test]
    fn a_tool_picture_never_replaces_a_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = for_tools::write_new_png(dir.path(), 7, b"one").expect("first");
        let second = for_tools::write_new_png(dir.path(), 7, b"two").expect("second");
        assert_eq!(
            (first.as_str(), second.as_str()),
            ("screenshot-7.png", "screenshot-7-2.png")
        );
        assert_eq!(std::fs::read(dir.path().join(first)).expect("read"), b"one");
    }

    #[cfg(feature = "work-product")]
    fn front_state(url: &str) -> zephium_ipc::ItemsState {
        zephium_ipc::ItemsState {
            projection_revision: String::new(),
            profile: Some(zephium_ipc::ProfileView {
                id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
                name: "Profile".into(),
                kind: zephium_ipc::ProfileKindView::Default,
            }),
            spaces: Vec::new(),
            active_space_id: None,
            nodes: Vec::new(),
            tabs: vec![zephium_ipc::TabView {
                id: "tab".into(),
                projection_revision: String::new(),
                title: "Page".into(),
                url: Some(url.into()),
                content: zephium_ipc::TabContentView::Web,
                loading: false,
                page_request: None,
                page_request_serial: None,
                availability: None,
                failure: None,
                certificate_exception: false,
                can_go_back: false,
                can_go_forward: false,
                icon: None,
                capture: None,
                zoom: None,
                audio: None,
                extension_name: None,
                pdf: None,
                essential: None,
            }],
            active: Some("tab".into()),
            split_group: None,
        }
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn a_page_on_a_sensitive_site_is_marked_in_front() {
        let bank = front_state("https://www.chase.com/accounts");
        let normal = front_state("https://example.com/");
        assert!(front_of(&bank).is_some_and(|front| front.sensitive));
        assert!(front_of(&normal).is_some_and(|front| !front.sensitive));
    }

    #[cfg(feature = "work-product")]
    fn front_of(state: &zephium_ipc::ItemsState) -> Option<for_tools::FrontPage> {
        let mut front = for_tools::Front::default();
        front.items(state);
        front.page
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn a_page_that_loads_in_the_tab_in_front_is_found() {
        let mut blank = front_state("https://example.com/");
        let loaded = blank.tabs[0].clone();
        blank.tabs[0].url = None;
        let mut front = for_tools::Front::default();
        front.items(&blank);
        assert!(front.page.is_none());

        let mut other = loaded.clone();
        other.id = "other".into();
        front.tab(&other);
        assert!(front.page.is_none());

        front.tab(&loaded);
        assert!(front.page.as_ref().is_some_and(|page| page.tab == "tab"));

        let mut left = loaded;
        left.url = None;
        front.tab(&left);
        assert!(front.page.is_none());
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn a_private_window_has_no_page_in_front() {
        let mut state = front_state("https://example.com/");
        if let Some(profile) = state.profile.as_mut() {
            profile.kind = zephium_ipc::ProfileKindView::Incognito;
        }
        let mut front = for_tools::Front::default();
        front.items(&state);
        front.tab(&state.tabs[0]);
        assert!(front.page.is_none());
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
