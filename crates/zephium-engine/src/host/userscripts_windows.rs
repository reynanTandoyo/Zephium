//! Fork (T-950): per-site user scripts on Windows. Each enabled user script
//! of a profile is one script WebView2 runs as every document of a view is
//! created (the same swap-in the ad blocker's scriptlets use). The script
//! matches `location` itself and runs in the page's main world; it has no
//! channel to the browser. Programs are kept in memory only: the application
//! sends them whenever a profile's scripts change, and a new view gets them
//! before its first navigation. One script per program, so a script that does
//! not parse loses only itself.
//!
//! Diagnostics carry counts only: never a script's text, name or any URL.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows_core::HSTRING;
use wry::WebViewExtWindows;
use zephium_core::ids::ProfileId;
use zephium_core::session::MAX_SESSION_PROFILES;

use super::EngineHost;

/// How long a view's first navigation waits for WebView2 to take the
/// programs; a view that misses them runs the page without.
const READY_WITHIN: Duration = Duration::from_secs(2);

/// One script's program and its digest.
struct Program {
    source: Arc<str>,
    digest: [u8; 32],
}

thread_local! {
    /// The programs of each profile; the host's own thread is the only reader.
    static PROGRAMS: RefCell<HashMap<ProfileId, Rc<Vec<Program>>>> = RefCell::default();
}

fn programs_of(profile: ProfileId) -> Option<Rc<Vec<Program>>> {
    PROGRAMS.with(|programs| programs.borrow().get(&profile).cloned())
}

#[derive(Default)]
struct Slot {
    /// Digests of the programs this view was last given, in order.
    wanted: Vec<[u8; 32]>,
    /// WebView2's ids of the adds it confirmed for `wanted`.
    ids: Vec<String>,
    /// Counts replacements, so a late add of an older set removes itself.
    generation: u64,
    /// Adds of the current set that have answered, taken or not.
    settled: usize,
    failed: usize,
}

/// The user scripts one view runs.
#[derive(Default)]
pub(super) struct ViewUserScripts(Rc<RefCell<Slot>>);

fn remove(core: &ICoreWebView2, id: &str) {
    // SAFETY: the view's core stays on its creating STA, where this runs.
    let _ = unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) };
}

/// Handles the window messages that deliver WebView2's completions, waiting
/// for one at most until `deadline`.
fn pump_until(deadline: Instant) {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, TranslateMessage, MSG,
        MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
    };
    let mut message = MSG::default();
    // SAFETY: plain message handling on the view's own STA.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        let wait = u32::try_from(left.as_millis()).unwrap_or(u32::MAX).min(20);
        MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

/// Replaces the programs a view runs with `wanted`, starting the adds without
/// waiting for them. False when the view already has exactly this set.
fn replace(view: &wry::WebView, slot: &ViewUserScripts, wanted: &[Program]) -> bool {
    let digests: Vec<[u8; 32]> = wanted.iter().map(|program| program.digest).collect();
    if slot.0.borrow().wanted == digests {
        return false;
    }
    let core = view.webview();
    let generation = {
        let mut state = slot.0.borrow_mut();
        for id in state.ids.drain(..) {
            remove(&core, &id);
        }
        state.wanted = digests;
        state.generation += 1;
        state.settled = 0;
        state.failed = 0;
        state.generation
    };
    for program in wanted {
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new({
            let (state, core) = (slot.0.clone(), core.clone());
            move |error, id| {
                let mut state = state.borrow_mut();
                let id = error.ok().map(|()| id);
                if state.generation == generation {
                    state.settled += 1;
                    match id {
                        Some(id) => state.ids.push(id),
                        None => state.failed += 1,
                    }
                } else if let Some(id) = id {
                    // A newer set replaced this one while it was being added.
                    remove(&core, &id);
                }
                Ok(())
            }
        }));
        // SAFETY: the view's core stays on its creating STA, where this runs.
        let started = unsafe {
            core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(&*program.source), &handler)
        };
        if started.is_err() {
            let mut state = slot.0.borrow_mut();
            state.settled += 1;
            state.failed += 1;
        }
    }
    true
}

/// Puts the profile's user scripts on a view about to navigate, waiting for
/// WebView2 to take them so the first document runs them.
pub(super) fn ensure_view(profile: ProfileId, view: &wry::WebView, slot: &ViewUserScripts) {
    let programs = programs_of(profile);
    let wanted: &[Program] = programs.as_deref().map_or(&[], Vec::as_slice);
    if !replace(view, slot, wanted) || wanted.is_empty() {
        return;
    }
    let deadline = Instant::now() + READY_WITHIN;
    while slot.0.borrow().settled < wanted.len() && Instant::now() < deadline {
        pump_until(deadline);
    }
    let state = slot.0.borrow();
    if state.settled < wanted.len() || state.failed > 0 {
        eprintln!(
            "user scripts: a view navigates without {} of {} scripts ({} refused, rest not taken in time)",
            wanted.len() - state.ids.len().min(wanted.len()),
            wanted.len(),
            state.failed
        );
    }
}

impl EngineHost {
    /// Sets the user scripts of a profile and puts them on its open views;
    /// their documents from now on run them. Empty removes them.
    pub(crate) fn set_user_scripts(&mut self, profile: ProfileId, programs: Vec<Arc<str>>) {
        if self.erasure_tombstones.contains(&profile) {
            return;
        }
        let known = PROGRAMS.with(|all| all.borrow().contains_key(&profile));
        let full = PROGRAMS.with(|all| all.borrow().len() >= MAX_SESSION_PROFILES);
        if !known && (full || programs.is_empty()) {
            if full && !programs.is_empty() {
                eprintln!("user scripts: a profile was refused, too many profiles hold scripts");
            }
            return;
        }
        let count = programs.len();
        let list: Vec<Program> = programs
            .into_iter()
            .map(|source| Program {
                digest: Sha256::digest(source.as_bytes()).into(),
                source,
            })
            .collect();
        let list = Rc::new(list);
        PROGRAMS.with(|all| {
            let mut all = all.borrow_mut();
            if list.is_empty() {
                all.remove(&profile);
            } else {
                all.insert(profile, list.clone());
            }
        });
        let ids: Vec<_> = self
            .partitions
            .iter()
            .filter_map(|(id, partition)| (partition.profile() == profile).then_some(*id))
            .collect();
        let mut touched = 0_usize;
        for id in ids {
            let Some(observed) = self.views.get(&id) else {
                continue;
            };
            if replace(&observed.view, &observed.scriptlet.1, &list) {
                touched += 1;
            }
        }
        eprintln!(
            "user scripts: {count} scripts set for a profile, {} open views updated",
            touched
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_of_an_unknown_profile_are_none() {
        assert!(programs_of(ProfileId::generate()).is_none());
    }

    #[test]
    fn a_fresh_slot_wants_nothing() {
        let slot = ViewUserScripts::default();
        let state = slot.0.borrow();
        assert!(state.wanted.is_empty() && state.ids.is_empty());
        assert_eq!(state.generation, 0);
    }
}
