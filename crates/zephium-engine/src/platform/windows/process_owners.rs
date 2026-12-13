//! Fork (T-837): which WebView2 processes a page environment runs, what each
//! one is for, and which pages its renderers host. The Resources tool asks
//! only while it is open. Titles go to the privileged chrome and nowhere
//! else.

use webview2_com::GetProcessExtendedInfosCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Environment, ICoreWebView2Environment13,
    ICoreWebView2ProcessExtendedInfoCollection, COREWEBVIEW2_PROCESS_KIND_BROWSER,
    COREWEBVIEW2_PROCESS_KIND_GPU, COREWEBVIEW2_PROCESS_KIND_RENDERER,
    COREWEBVIEW2_PROCESS_KIND_SANDBOX_HELPER, COREWEBVIEW2_PROCESS_KIND_UTILITY,
};
use windows::core::PWSTR;
use windows_core::Interface;

use super::page_memory::{frames_safe, page_of};
use crate::process_use::ProcessRole;

const PROCESS_LIMIT: u32 = 1_024;
const FRAME_LIMIT: usize = 4_096;
const TITLE_UNITS: usize = 1_024;
const TITLE_BYTES: usize = 4 * 1_024;

/// One process: its id, role, and the main frames its renderer hosts.
pub(crate) type Listed = (u32, ProcessRole, Vec<u32>);

/// Lists every process of `environment` and calls `done` with them when
/// WebView2 answers. False, with `done` dropped unrun, when this runtime
/// cannot list frames, or while the GPU process restarts, which can make
/// asking for frames fault.
pub(crate) fn list_processes(
    environment: &ICoreWebView2Environment,
    done: impl FnOnce(Vec<Listed>) + 'static,
) -> bool {
    if !frames_safe(environment) {
        return false;
    }
    let Ok(environment) = environment.cast::<ICoreWebView2Environment13>() else {
        return false;
    };
    let handler =
        GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, infos| {
            let listed = match (result, infos) {
                (Ok(()), Some(infos)) => processes(&infos),
                _ => Vec::new(),
            };
            done(listed);
            Ok(())
        }));
    // SAFETY: the environment's own UI thread; the handler owns its state.
    unsafe { environment.GetProcessExtendedInfos(&handler) }.is_ok()
}

fn role_of(
    kind: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PROCESS_KIND,
) -> ProcessRole {
    if kind == COREWEBVIEW2_PROCESS_KIND_BROWSER {
        ProcessRole::Browser
    } else if kind == COREWEBVIEW2_PROCESS_KIND_RENDERER {
        ProcessRole::Renderer
    } else if kind == COREWEBVIEW2_PROCESS_KIND_GPU {
        ProcessRole::Gpu
    } else if kind == COREWEBVIEW2_PROCESS_KIND_UTILITY
        || kind == COREWEBVIEW2_PROCESS_KIND_SANDBOX_HELPER
    {
        ProcessRole::Utility
    } else {
        ProcessRole::Other
    }
}

fn processes(infos: &ICoreWebView2ProcessExtendedInfoCollection) -> Vec<Listed> {
    let mut count = 0_u32;
    // SAFETY: a live collection from the completed query.
    if unsafe { infos.Count(&mut count) }.is_err() {
        return Vec::new();
    }
    let mut listed = Vec::new();
    for index in 0..count.min(PROCESS_LIMIT) {
        // SAFETY: index is below the collection's own count.
        let Ok(info) = (unsafe { infos.GetValueAtIndex(index) }) else {
            continue;
        };
        let Ok(process) = (unsafe { info.ProcessInfo() }) else {
            continue;
        };
        let (mut kind, mut pid) = (Default::default(), 0_i32);
        // SAFETY: live process info and initialized out values.
        if unsafe { process.Kind(&mut kind) }.is_err()
            || unsafe { process.ProcessId(&mut pid) }.is_err()
        {
            continue;
        }
        let Ok(pid) = u32::try_from(pid) else {
            continue;
        };
        let role = role_of(kind);
        let mut pages = Vec::new();
        if role == ProcessRole::Renderer {
            // Keep the collection alive until its iterator is dropped.
            // WebView2's iterator borrows its backing storage; releasing
            // `frames` inside an and_then before GetCurrent can cause a
            // native access violation (see page_memory.rs).
            // SAFETY: live collection and iterator, walked to a bounded end.
            if let Ok(frames) = unsafe { info.AssociatedFrameInfos() } {
                if let Ok(iterator) = unsafe { frames.GetIterator() } {
                    let mut more = windows_core::BOOL::default();
                    for _ in 0..FRAME_LIMIT {
                        if unsafe { iterator.HasCurrent(&mut more) }.is_err() || !more.as_bool() {
                            break;
                        }
                        if let Some(page) = unsafe { iterator.GetCurrent() }.ok().and_then(page_of)
                        {
                            pages.push(page);
                        }
                        if unsafe { iterator.MoveNext(&mut more) }.is_err() {
                            break;
                        }
                    }
                }
            }
        }
        listed.push((pid, role, pages));
    }
    listed
}

/// The title of the page in `core`, as the document set it, bounded. Empty
/// when it has none or cannot be read.
pub(crate) fn tab_title(core: &ICoreWebView2) -> String {
    let mut raw = PWSTR::null();
    // SAFETY: `core` is live on its STA and `raw` is initialized out storage
    // the bounded helper frees exactly once.
    if unsafe { core.DocumentTitle(&mut raw) }.is_err() {
        return String::new();
    }
    super::take_pwstr_bounded(raw, TITLE_UNITS, TITLE_BYTES).unwrap_or_default()
}
