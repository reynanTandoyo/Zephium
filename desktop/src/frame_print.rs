//! Fork-owned (T-740): prints the calling privileged page.
//!
//! Every privileged WebView locks `window.print` and `execCommand("print")`
//! at document creation (`PAGE_PRINT_DENY_SCRIPT`), so the frame's own
//! `window.print()` does nothing. Mail's Print message asks here instead:
//! the trusted native command opens WebView2's print dialog for the window
//! that asked, and only for the main window or a popped-out mail window.

use tauri::WebviewWindow;

use crate::{authorize, CallerPolicy};

/// Opens the system print dialog for the calling window's own page. The page
/// has already put what should be printed in place behind its print styles.
#[tauri::command]
#[specta::specta]
pub(crate) fn frame_print(caller: WebviewWindow) -> bool {
    if !authorize(&caller, CallerPolicy::MainOrMail, "frame_print") {
        return false;
    }
    caller.print().is_ok()
}
