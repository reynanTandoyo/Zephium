//! Mail windows (T-714): a message or a message being written, popped out of
//! Mail into a window of its own. Mail stays in the main window by default;
//! the Pop out button in the reading pane and the composer opens one of
//! these. Each window is privileged chrome (`mail-window.html`) named by its
//! label, `mailwin-<id>`, and asks once for what it shows: the request is
//! kept here from the pop out until that window takes it. Mail commands admit
//! these windows as they admit the main window, and Mail's change events
//! reach them too, so a window follows the same accounts and folders.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use tauri::{Manager, WebviewWindow};

use crate::mail::MailMessageV1;
use crate::{authorize, shutdown_started, CallerPolicy};

const LABEL_PREFIX: &str = "mailwin-";
/// Open mail windows at most; a further pop out is refused.
pub(crate) const MAX_MAIL_WINDOWS: usize = 8;
/// A request is at most this large as JSON: the text of a long message, its
/// HTML part and its header.
const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_REFERENCES: usize = 100;
const MAX_FIELD_BYTES: usize = 16 * 1024;
const WIDTH: f64 = 860.0;
const HEIGHT: f64 = 720.0;
const MIN_WIDTH: f64 = 480.0;
const MIN_HEIGHT: f64 = 420.0;

/// A message being written, carried to the window that goes on with it.
/// Attachments stay behind: the composer offers Pop out only without them.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
pub(crate) struct MailWindowComposeV1 {
    pub(crate) account: String,
    pub(crate) to: String,
    pub(crate) cc: String,
    pub(crate) bcc: String,
    pub(crate) subject: String,
    pub(crate) text: String,
    /// `plain`, `rich` or `markdown`.
    pub(crate) format: String,
    pub(crate) html: Option<String>,
    pub(crate) in_reply_to: Option<String>,
    pub(crate) references: Vec<String>,
    /// The Message-ID of the copy in Drafts, which the window replaces when
    /// it saves again.
    pub(crate) draft_id: Option<String>,
}

/// What a mail window shows.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum MailWindowRequestV1 {
    Message {
        account: String,
        folder: String,
        message: MailMessageV1,
    },
    Compose {
        compose: MailWindowComposeV1,
    },
}

impl MailWindowRequestV1 {
    /// Bounded and well formed: sizes, counts and the compose format.
    fn admitted(&self) -> bool {
        let small = |value: &str| value.len() <= MAX_FIELD_BYTES;
        let fits = serde_json::to_vec(self).is_ok_and(|json| json.len() <= MAX_REQUEST_BYTES);
        fits && match self {
            Self::Message {
                account,
                folder,
                message,
            } => {
                !account.is_empty()
                    && small(account)
                    && !folder.is_empty()
                    && small(folder)
                    && message.references.len() <= MAX_REFERENCES
            }
            Self::Compose { compose } => {
                !compose.account.is_empty()
                    && [
                        &compose.account,
                        &compose.to,
                        &compose.cc,
                        &compose.bcc,
                        &compose.subject,
                    ]
                    .iter()
                    .all(|value| small(value))
                    && matches!(compose.format.as_str(), "plain" | "rich" | "markdown")
                    && compose.references.len() <= MAX_REFERENCES
                    && compose.references.iter().all(|value| small(value))
                    && compose.in_reply_to.as_deref().is_none_or(small)
                    && compose.draft_id.as_deref().is_none_or(small)
            }
        }
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);
/// Requests waiting for their window to take them.
static REQUESTS: Mutex<Option<HashMap<u64, MailWindowRequestV1>>> = Mutex::new(None);

fn requests() -> MutexGuard<'static, Option<HashMap<u64, MailWindowRequestV1>>> {
    REQUESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn label(window: u64) -> String {
    format!("{LABEL_PREFIX}{window}")
}

/// The window a label names: canonical decimal only.
pub(crate) fn window_of(label: &str) -> Option<u64> {
    let digits = label.strip_prefix(LABEL_PREFIX)?;
    if digits.is_empty()
        || digits.len() > 20
        || digits.starts_with('0')
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

/// Every open mail window's label.
pub(crate) fn labels(app: &tauri::AppHandle) -> Vec<String> {
    app.webview_windows()
        .into_keys()
        .filter(|label| window_of(label).is_some())
        .collect()
}

struct Factory {
    url: tauri::Url,
    #[cfg(target_os = "windows")]
    runtime: std::path::PathBuf,
}

pub(crate) fn install(
    app: &tauri::AppHandle,
    url: tauri::Url,
    #[cfg(target_os = "windows")] runtime: std::path::PathBuf,
) {
    app.manage(Factory {
        url,
        #[cfg(target_os = "windows")]
        runtime,
    });
}

/// Opens a mail window for a message or a message being written, and answers
/// once the window is made. False when Mail is off, the private window is in
/// front, too many are open, the request is malformed or the window could
/// not be made (T-754).
///
/// The command is async, so the window is built on a later turn of the main
/// event loop, never inside this IPC callback: a WebView2 controller created
/// inside another webview's IPC callback never completes, and the build gave
/// up with `TaskCanceled` (the first pop out only worked because the launcher
/// was not made yet, which deferred it).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mail_pop_out(
    caller: WebviewWindow,
    app: tauri::AppHandle,
    request: MailWindowRequestV1,
) -> bool {
    if !authorize(&caller, CallerPolicy::Main, "mail_pop_out")
        || shutdown_started(&app)
        || !crate::mail::enabled()
        || crate::private_window::private_in_front()
        || !request.admitted()
        || labels(&app).len() >= MAX_MAIL_WINDOWS
    {
        return false;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    requests()
        .get_or_insert_with(HashMap::new)
        .insert(id, request);
    let (done, built) = tokio::sync::oneshot::channel::<bool>();
    let handle = app.clone();
    let build_on_main = move || {
        let _ = done.send(build(&handle, id));
    };
    #[cfg(target_os = "windows")]
    let scheduled = crate::overlay::request(&app, move |_| build_on_main());
    #[cfg(not(target_os = "windows"))]
    let scheduled = app.run_on_main_thread(build_on_main).is_ok();
    // A build that was dropped unrun (shutdown, a full queue) counts as failed.
    let opened = scheduled && built.await.unwrap_or(false);
    if !opened {
        forget(id);
        crate::write_diagnostic(format_args!("mail window: not opened"));
    }
    opened
}

/// What this window shows, once: a reload finds nothing and closes.
#[tauri::command]
#[specta::specta]
pub(crate) fn mail_window_request(caller: WebviewWindow) -> Option<MailWindowRequestV1> {
    let id = window_of(caller.label())?;
    if !authorize(&caller, CallerPolicy::MailWindow, "mail_window_request") {
        return None;
    }
    requests().as_mut()?.remove(&id)
}

fn forget(id: u64) {
    if let Some(waiting) = requests().as_mut() {
        waiting.remove(&id);
    }
}

fn build(app: &tauri::AppHandle, id: u64) -> bool {
    if cfg!(not(any(target_os = "macos", target_os = "windows"))) || shutdown_started(app) {
        return false;
    }
    let Some(factory) = app.try_state::<Factory>() else {
        return false;
    };
    let label = label(id);
    if app.get_webview_window(&label).is_some() {
        return false;
    }
    let Ok(bootstrap) = tauri::Url::parse(crate::PRIVILEGED_BOOTSTRAP_URL) else {
        return false;
    };
    let builder =
        tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::External(bootstrap))
            .title("Zephium Mail")
            .incognito(true)
            .devtools(cfg!(debug_assertions))
            .general_autofill_enabled(false)
            .initialization_script_for_all_frames(zephium_engine::PAGE_PRINT_DENY_SCRIPT)
            .on_download(|_, _| false)
            .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
            .on_web_resource_request(|_, response| {
                crate::harden_privileged_headers(response.headers_mut())
            })
            .inner_size(WIDTH, HEIGHT)
            .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
            .visible(false);
    #[cfg(target_os = "windows")]
    let builder = builder
        .data_directory(factory.runtime.clone())
        .additional_browser_args(crate::qa_control::privileged_browser_args());
    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            crate::write_diagnostic(format_args!("mail window: build failed: {error}"));
            return false;
        }
    };
    let fail = |window: &WebviewWindow| {
        let _ = window.destroy();
        false
    };
    #[cfg(target_os = "macos")]
    if !crate::platform::imp::harden_privileged(&window) {
        return fail(&window);
    }
    #[cfg(target_os = "windows")]
    if let Err(error) = crate::platform::imp::harden_privileged(
        &window,
        &factory.runtime,
        crate::platform::imp::PrivilegedEnvironment::Joined(crate::overlay::PANEL_LABEL),
    ) {
        crate::write_diagnostic(format_args!("mail window: refused: {error}"));
        return fail(&window);
    }
    // A window closed before it took its request leaves nothing behind.
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            forget(id);
        }
    });
    if window.navigate(factory.url.clone()).is_err() {
        return fail(&window);
    }
    true
}

/// The window's page is drawn: it is shown and brought forward.
#[tauri::command]
#[specta::specta]
pub(crate) fn mail_window_ready(caller: WebviewWindow) -> bool {
    if window_of(caller.label()).is_none()
        || !authorize(&caller, CallerPolicy::MailWindow, "mail_window_ready")
    {
        return false;
    }
    let shown = caller.show().is_ok();
    let _ = caller.set_focus();
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compose() -> MailWindowComposeV1 {
        MailWindowComposeV1 {
            account: "a1".into(),
            to: "bob@example.com".into(),
            cc: String::new(),
            bcc: String::new(),
            subject: "Hi".into(),
            text: "Hello".into(),
            format: "plain".into(),
            html: None,
            in_reply_to: None,
            references: Vec::new(),
            draft_id: None,
        }
    }

    #[test]
    fn a_label_names_one_window_in_canonical_decimal() {
        assert_eq!(window_of(&label(7)), Some(7));
        for bad in [
            "mailwin-",
            "mailwin-07",
            "mailwin-x",
            "mini-7",
            "mailwin-1a",
            "main",
        ] {
            assert_eq!(window_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_request_is_bounded_and_well_formed() {
        assert!(MailWindowRequestV1::Compose { compose: compose() }.admitted());
        let mut bad = compose();
        bad.format = "html".into();
        assert!(!MailWindowRequestV1::Compose { compose: bad }.admitted());
        let mut empty = compose();
        empty.account.clear();
        assert!(!MailWindowRequestV1::Compose { compose: empty }.admitted());
        let mut long = compose();
        long.subject = "x".repeat(MAX_FIELD_BYTES + 1);
        assert!(!MailWindowRequestV1::Compose { compose: long }.admitted());
        let mut huge = compose();
        huge.text = "x".repeat(MAX_REQUEST_BYTES);
        assert!(!MailWindowRequestV1::Compose { compose: huge }.admitted());
        let mut many = compose();
        many.references = vec!["<a@b>".into(); MAX_REFERENCES + 1];
        assert!(!MailWindowRequestV1::Compose { compose: many }.admitted());
    }

    #[test]
    fn a_request_is_taken_once() {
        requests().get_or_insert_with(HashMap::new).insert(
            9_000_001,
            MailWindowRequestV1::Compose { compose: compose() },
        );
        assert!(requests().as_mut().unwrap().remove(&9_000_001).is_some());
        assert!(requests().as_mut().unwrap().remove(&9_000_001).is_none());
        forget(9_000_002);
    }
}
