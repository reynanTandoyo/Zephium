//! Fork (T-1240): lets a website ask for notifications on Windows. WebView2
//! never shows a question of its own for them: a request nobody answers is
//! refused. This listener runs after the one that decides every permission and
//! only takes a request that one left to a question. It holds the request open,
//! has the shell show Zephium's card, and answers with the person's choice.
//!
//! A request that is dropped for any reason is refused. "Always" and "never"
//! are saved by WebView2 in the profile, where the site list reads them, so
//! nothing is asked again; "this time" is not saved.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Deferral, ICoreWebView2PermissionRequestedEventArgs,
    ICoreWebView2PermissionRequestedEventArgs3, COREWEBVIEW2_PERMISSION_KIND,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    COREWEBVIEW2_PERMISSION_STATE_DENY,
};
use webview2_com::{take_pwstr, PermissionRequestedEventHandler};
use windows_core::{Interface, PWSTR};
use wry::WebViewExtWindows;
use zephium_core::ids::{ItemId, ProfileId};
use zephium_core::permissions::{
    PageOrigin, PagePermissionKind, PagePermissionRequest, PagePermissionRequestId,
    PagePermissionRequestKind, PagePermissionRequestSettlement as Settlement,
    MAX_PENDING_PAGE_PERMISSION_REQUESTS,
};
use zephium_core::ports::engine::EngineEvent;

use super::permits::EventPermit;
use crate::navigation_epoch::{NavigationEpoch, NavigationEpochTracker};

/// Outlives the shell's two-minute deadline, so a card on screen always has
/// its request behind it.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(125);

/// The state to answer with and whether the profile keeps it. An Allow counts
/// only while the page that asked is still the one in front.
fn answer(settlement: Settlement, current: bool) -> (bool, bool) {
    match settlement {
        Settlement::Allow => (current, false),
        Settlement::AllowAlways => (current, current),
        Settlement::Deny => (false, false),
        Settlement::DenyAlways => (false, true),
    }
}

/// One request WebView2 waits for. Dropping it refuses.
struct Held {
    args: ICoreWebView2PermissionRequestedEventArgs3,
    deferral: Option<ICoreWebView2Deferral>,
}

impl Held {
    fn finish(&mut self, allow: bool, save: bool) {
        let Some(deferral) = self.deferral.take() else {
            return;
        };
        let state = if allow {
            COREWEBVIEW2_PERMISSION_STATE_ALLOW
        } else {
            COREWEBVIEW2_PERMISSION_STATE_DENY
        };
        // SAFETY: main-thread COM objects of one live event; the deferral is
        // completed exactly once. After the page closed these calls only fail.
        unsafe {
            let saved = self.args.SetSavesInProfile(save).is_ok();
            // What cannot be marked as not saved must not be allowed.
            let state = if saved {
                state
            } else {
                COREWEBVIEW2_PERMISSION_STATE_DENY
            };
            let _ = self.args.SetState(state);
            let _ = deferral.Complete();
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.finish(false, false);
    }
}

struct Pending {
    held: Held,
    profile: ProfileId,
    item: ItemId,
    window: isize,
    permit: EventPermit,
    navigation: NavigationEpochTracker,
    epoch: NavigationEpoch,
    _watchdog: crate::platform::imp::ContentPolicyTimeout,
}

thread_local! {
    static PENDING: RefCell<HashMap<PagePermissionRequestId, Pending>> =
        RefCell::new(HashMap::new());
}

fn next_id() -> Option<PagePermissionRequestId> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    PagePermissionRequestId::new(NEXT.fetch_add(1, Ordering::Relaxed))
}

fn take(request: PagePermissionRequestId) -> Option<Pending> {
    PENDING.with(|pending| pending.borrow_mut().remove(&request))
}

/// Answers `request` as the shell decided; an unknown or foreign one is left.
pub(crate) fn settle(
    profile: ProfileId,
    item: ItemId,
    request: PagePermissionRequestId,
    settlement: Settlement,
) {
    let ours = PENDING.with(|pending| {
        pending
            .borrow()
            .get(&request)
            .is_some_and(|entry| entry.profile == profile && entry.item == item)
    });
    let Some(mut entry) = ours.then(|| take(request)).flatten() else {
        return;
    };
    let current = entry.permit.active_token().is_some()
        && entry.navigation.is_current(entry.epoch)
        && crate::platform::imp::permission_window_is_foreground(entry.window);
    let (allow, save) = answer(settlement, current);
    entry.held.finish(allow, save);
}

/// What a page's listener knows about its page.
pub(super) struct Asker {
    pub(super) window: isize,
    pub(super) profile: ProfileId,
    pub(super) item: Rc<Cell<ItemId>>,
    pub(super) permit: EventPermit,
    pub(super) navigation: NavigationEpochTracker,
}

impl Asker {
    /// Takes the request when the card can ask for it.
    fn ask(
        &self,
        args: &ICoreWebView2PermissionRequestedEventArgs,
    ) -> windows_core::Result<Option<EngineEvent>> {
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
        // SAFETY: callback-scoped event arguments and initialized out values.
        unsafe {
            args.PermissionKind(&mut kind)?;
            args.State(&mut state)?;
        }
        // The listener before this one refuses everything a background page or
        // a Never in Settings asks, and allows what Settings allows; it leaves
        // the default state only where a question is due.
        if kind != COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS
            || state != COREWEBVIEW2_PERMISSION_STATE_DEFAULT
            || !super::default_permissions::asks(wry::PermissionKind::Notifications)
        {
            return Ok(None);
        }
        let mut uri = PWSTR::null();
        // SAFETY: as above; the string is owned by the caller and freed by
        // `take_pwstr`.
        let uri = unsafe {
            args.Uri(&mut uri)?;
            take_pwstr(uri)
        };
        let item = self.item.get();
        let (Some(epoch), Some(origin), Some(id)) = (
            self.navigation.current_committed(),
            url::Url::parse(&uri)
                .ok()
                .and_then(|url| PageOrigin::from_url(&url).ok()),
            next_id(),
        ) else {
            return Ok(None);
        };
        let room = PENDING.with(|pending| {
            let pending = pending.borrow();
            pending.len() < MAX_PENDING_PAGE_PERMISSION_REQUESTS
                && !pending.values().any(|entry| entry.item == item)
        });
        if !room || self.permit.active_token().is_none() {
            return Ok(None);
        }
        let Some(watchdog) =
            crate::platform::imp::schedule_browser_timeout(REQUEST_TIMEOUT, move || {
                drop(take(id));
            })
        else {
            return Ok(None);
        };
        let held = Held {
            args: args.cast()?,
            // SAFETY: requested inside the callback, as the interface demands.
            deferral: Some(unsafe { args.GetDeferral()? }),
        };
        PENDING.with(|pending| {
            pending.borrow_mut().insert(
                id,
                Pending {
                    held,
                    profile: self.profile,
                    item,
                    window: self.window,
                    permit: self.permit.clone(),
                    navigation: self.navigation.clone(),
                    epoch,
                    _watchdog: watchdog,
                },
            )
        });
        Ok(Some(EngineEvent::PermissionRequested {
            id: item,
            profile: self.profile,
            navigation: epoch.presentation_id(),
            request: PagePermissionRequest {
                id,
                origin,
                kind: PagePermissionRequestKind::Single(PagePermissionKind::Notifications),
                blocked_by_system: false,
            },
        }))
    }
}

/// Listens on `view`. Without the listener requests are refused as before.
pub(super) fn install(view: &wry::WebView, asker: Asker, emit: impl Fn(EngineEvent) + 'static) {
    let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            if let Some(event) = asker.ask(&args)? {
                emit(event);
            }
        }
        Ok(())
    }));
    let mut token = 0_i64;
    // SAFETY: STA-owned core; the handler holds nothing of the view and goes
    // with it.
    let _ = unsafe { view.webview().add_PermissionRequested(&handler, &mut token) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_permission_answer_never_outlives_its_page() {
        assert_eq!(answer(Settlement::Allow, true), (true, false));
        assert_eq!(answer(Settlement::AllowAlways, true), (true, true));
        assert_eq!(answer(Settlement::DenyAlways, true), (false, true));
        assert_eq!(answer(Settlement::Deny, true), (false, false));
        // Gone or in the background: refused, and no Allow is saved.
        assert_eq!(answer(Settlement::Allow, false), (false, false));
        assert_eq!(answer(Settlement::AllowAlways, false), (false, false));
        assert_eq!(answer(Settlement::DenyAlways, false), (false, true));
    }
}
