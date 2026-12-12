//! The decisions a person saved through WebView2's own permission prompt,
//! read and changed through the human profile that holds them.

use zephium_core::ids::ProfileId;
#[cfg(target_os = "windows")]
use zephium_core::permissions::SitePermission;
use zephium_core::permissions::{
    PageOrigin, RememberedPagePermission, SitePermissionKind, SitePermissionSetDone,
    SitePermissionsDone,
};

#[cfg(target_os = "windows")]
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
    COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES,
    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
    COREWEBVIEW2_PERMISSION_STATE, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
    COREWEBVIEW2_PERMISSION_STATE_DEFAULT, COREWEBVIEW2_PERMISSION_STATE_DENY,
};

use super::EngineHost;

#[cfg(target_os = "windows")]
const KINDS: [(SitePermissionKind, COREWEBVIEW2_PERMISSION_KIND); 9] = [
    (
        SitePermissionKind::Camera,
        COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    ),
    (
        SitePermissionKind::Microphone,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    ),
    (
        SitePermissionKind::Geolocation,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
    ),
    (
        SitePermissionKind::Notifications,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
    ),
    (
        SitePermissionKind::ClipboardRead,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
    ),
    (
        SitePermissionKind::Midi,
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES,
    ),
    (
        SitePermissionKind::Sensors,
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
    ),
    (
        SitePermissionKind::LocalFonts,
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS,
    ),
    (
        SitePermissionKind::AutomaticDownloads,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
    ),
];

#[cfg(target_os = "windows")]
fn native_kind(kind: SitePermissionKind) -> Option<COREWEBVIEW2_PERMISSION_KIND> {
    KINDS
        .iter()
        .find(|(candidate, _)| *candidate == kind)
        .map(|(_, native)| *native)
}

#[cfg(target_os = "windows")]
fn site_kind(native: COREWEBVIEW2_PERMISSION_KIND) -> Option<SitePermissionKind> {
    KINDS
        .iter()
        .find(|(_, candidate)| *candidate == native)
        .map(|(kind, _)| *kind)
}

#[cfg(target_os = "windows")]
fn native_state(decision: Option<RememberedPagePermission>) -> COREWEBVIEW2_PERMISSION_STATE {
    match decision {
        Some(RememberedPagePermission::Allow) => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        Some(RememberedPagePermission::Deny) => COREWEBVIEW2_PERMISSION_STATE_DENY,
        None => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    }
}

#[cfg(target_os = "windows")]
fn decision(state: COREWEBVIEW2_PERMISSION_STATE) -> Option<RememberedPagePermission> {
    match state {
        COREWEBVIEW2_PERMISSION_STATE_ALLOW => Some(RememberedPagePermission::Allow),
        COREWEBVIEW2_PERMISSION_STATE_DENY => Some(RememberedPagePermission::Deny),
        _ => None,
    }
}

/// WebView2 reports origins with a trailing slash; only a canonical tuple
/// origin Zephium itself could have prompted for is listed.
#[cfg(target_os = "windows")]
fn listed(
    origin: &str,
    kind: COREWEBVIEW2_PERMISSION_KIND,
    state: COREWEBVIEW2_PERMISSION_STATE,
) -> Option<SitePermission> {
    let url = url::Url::parse(origin).ok()?;
    Some(SitePermission {
        scheme: None,
        origin: PageOrigin::from_url(&url).ok()?,
        kind: site_kind(kind)?,
        decision: decision(state)?,
    })
}

/// Fork (T-772): whether a saved entry could be the decision of a page the
/// sleep gate asks about. A page's origin is read with the same
/// `PageOrigin::from_url`, so an origin that is not a page origin (such as an
/// extension's own `chrome-extension://` origin) matches no page, and a page
/// whose origin cannot be read stays awake anyway; an entry that is neither
/// allow nor deny decides nothing. One such entry once made the whole read
/// unreadable, which kept every page of the profile awake for good.
#[cfg(target_os = "windows")]
fn could_name_a_page(origin: Option<&str>, state: COREWEBVIEW2_PERMISSION_STATE) -> bool {
    decision(state).is_some()
        && origin
            .and_then(|origin| url::Url::parse(origin).ok())
            .is_some_and(|url| PageOrigin::from_url(&url).is_ok())
}

#[cfg(any(target_os = "windows", test))]
fn permission_read_limit(count: u32, complete: bool) -> Option<u32> {
    let max = zephium_core::permissions::MAX_SITE_PERMISSIONS as u32;
    if complete && count > max {
        None
    } else {
        Some(count.min(max + 1))
    }
}

#[cfg(any(target_os = "windows", test))]
fn snapshot_entry<T>(complete: bool, known: bool, entry: Option<T>) -> Option<Option<T>> {
    if complete && known && entry.is_none() {
        None
    } else {
        Some(entry)
    }
}

/// Fork (T-772): the stage at which a complete snapshot (the sleep gate's
/// read) answered nothing. Logged by stage only, never with an origin.
#[cfg(any(target_os = "windows", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SnapshotUnreadable {
    NoProfile,
    CallRefused,
    StatusError,
    NoCollection,
    NativeError,
    TooManyEntries,
    UnlistedEntry(i32),
}

#[cfg(any(target_os = "windows", test))]
impl std::fmt::Display for SnapshotUnreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoProfile => f.write_str("no profile"),
            Self::CallRefused => f.write_str("call refused"),
            Self::StatusError => f.write_str("status error"),
            Self::NoCollection => f.write_str("no collection"),
            Self::NativeError => f.write_str("native read error"),
            Self::TooManyEntries => f.write_str("too many entries"),
            Self::UnlistedEntry(kind) => write!(f, "unlisted entry of known kind {kind}"),
        }
    }
}

/// Fork (T-772): the line to log for one profile's snapshot outcome, once
/// per change: the same stage repeating every refresh stays quiet until a
/// different outcome, a readable snapshot (`None`) included, occurs.
#[cfg(any(target_os = "windows", test))]
fn snapshot_note(
    last: &mut std::collections::HashMap<ProfileId, SnapshotUnreadable>,
    profile: ProfileId,
    outcome: Option<SnapshotUnreadable>,
) -> Option<String> {
    let Some(reason) = outcome else {
        last.remove(&profile);
        return None;
    };
    if last.get(&profile) == Some(&reason) {
        return None;
    }
    // Bounded: forgetting every note at worst repeats one line per profile.
    if last.len() >= 64 && !last.contains_key(&profile) {
        last.clear();
    }
    last.insert(profile, reason);
    Some(format!("site-permissions: snapshot unreadable ({reason})"))
}

#[cfg(target_os = "windows")]
fn note_snapshot(profile: ProfileId, outcome: Option<SnapshotUnreadable>) {
    static LAST: std::sync::Mutex<
        Option<std::collections::HashMap<ProfileId, SnapshotUnreadable>>,
    > = std::sync::Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(line) = snapshot_note(last.get_or_insert_with(Default::default), profile, outcome) {
        eprintln!("{line}");
    }
}

impl EngineHost {
    /// The WebView2 profile holding `profile`'s saved decisions, admitted as
    /// a data call is, and whether a hidden page was opened to reach it.
    #[cfg(target_os = "windows")]
    fn human_profile(
        &mut self,
        profile: ProfileId,
        snapshot: bool,
    ) -> Option<(
        webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile4,
        Option<super::lifecycle::TemporaryPage>,
    )> {
        use windows::core::Interface;
        use wry::WebViewExtWindows;
        if snapshot
            && self.profile_persistence_classes.get(&profile)
                == Some(&super::profiles::ProfilePersistenceClass::Ephemeral)
        {
            if self.erasure_tombstones.contains(&profile) {
                return None;
            }
            let view = self.views.iter().find_map(|(id, view)| {
                (self.partitions.get(id)
                    == Some(&zephium_core::ports::engine::Partition::Ephemeral(profile)))
                .then_some(view)
            })?;
            let native = crate::platform::imp::extensions::profile(&view.webview())
                .ok()?
                .cast()
                .ok()?;
            return Some((native, None));
        }
        let partition = zephium_core::ports::engine::Partition::Persistent(profile);
        super::browsing_data::admitted_profile(
            partition,
            &mut self.profile_persistence_classes,
            &self.erasure_tombstones,
        )
        .ok()?;
        self.reach_durable_profile(partition, |view| {
            crate::platform::imp::extensions::profile(&view.webview())
                .ok()?
                .cast()
                .ok()
        })
    }

    /// Closes a page opened only for one call once that call has answered.
    #[cfg(target_os = "windows")]
    fn after_answer<T: 'static>(
        page: Option<super::lifecycle::TemporaryPage>,
        done: Box<dyn FnOnce(T) + Send>,
    ) -> Box<dyn FnOnce(T) + Send> {
        let Some(page) = page else {
            return done;
        };
        Box::new(move |answer| {
            done(answer);
            drop(page);
        })
    }

    pub(crate) fn site_permissions(&mut self, profile: ProfileId, done: SitePermissionsDone) {
        self.read_site_permissions(profile, false, done);
    }

    pub(crate) fn site_permission_snapshot(
        &mut self,
        profile: ProfileId,
        done: SitePermissionsDone,
    ) {
        self.read_site_permissions(profile, true, done);
    }

    fn read_site_permissions(
        &mut self,
        profile: ProfileId,
        complete: bool,
        done: SitePermissionsDone,
    ) {
        #[cfg(target_os = "windows")]
        {
            use std::cell::Cell;
            use std::rc::Rc;
            let Some((native, page)) = self.human_profile(profile, complete) else {
                if complete {
                    note_snapshot(profile, Some(SnapshotUnreadable::NoProfile));
                }
                return done(None);
            };
            let done = Self::after_answer(page, done);
            let slot = Rc::new(Cell::new(Some(done)));
            let callback = slot.clone();
            let handler = webview2_com::GetNonDefaultPermissionSettingsCompletedHandler::create(
                Box::new(move |status, settings| {
                    let Some(done) = callback.take() else {
                        return Ok(());
                    };
                    // Fork (T-772): each refusal names its stage for the log.
                    let failed = |_: windows::core::Error| SnapshotUnreadable::NativeError;
                    let read = || -> Result<Vec<SitePermission>, SnapshotUnreadable> {
                        status.map_err(|_| SnapshotUnreadable::StatusError)?;
                        let Some(settings) = snapshot_entry(complete, true, settings)
                            .ok_or(SnapshotUnreadable::NoCollection)?
                        else {
                            return Ok(Vec::new());
                        };
                        let mut count = 0;
                        // SAFETY: the collection is live for this callback.
                        unsafe { settings.Count(&mut count) }.map_err(failed)?;
                        let mut entries = Vec::new();
                        // One past the cap, so the listing knows it is cut short.
                        let limit = permission_read_limit(count, complete)
                            .ok_or(SnapshotUnreadable::TooManyEntries)?;
                        for index in 0..limit {
                            // SAFETY: index is below the collection's Count.
                            let setting =
                                unsafe { settings.GetValueAtIndex(index) }.map_err(failed)?;
                            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                            let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
                            let mut origin = windows::core::PWSTR::null();
                            // SAFETY: outputs are initialized and the string
                            // is freed by take_pwstr_bounded.
                            unsafe {
                                setting.PermissionKind(&mut kind).map_err(failed)?;
                                setting.PermissionState(&mut state).map_err(failed)?;
                            }
                            // SAFETY: native getter initializes its owned output;
                            // copy/free it even when the getter reports failure.
                            let received = unsafe { setting.PermissionOrigin(&mut origin) };
                            let bound = zephium_core::permissions::MAX_PAGE_ORIGIN_BYTES + 1;
                            let origin =
                                crate::platform::imp::take_pwstr_bounded(origin, bound, bound);
                            received.map_err(failed)?;
                            let entry = origin
                                .as_deref()
                                .and_then(|origin| listed(origin, kind, state));
                            // Fork (T-772): only an entry that could name a
                            // page's decision makes a complete read fail.
                            let known = site_kind(kind).is_some()
                                && could_name_a_page(origin.as_deref(), state);
                            entries.extend(
                                snapshot_entry(complete, known, entry)
                                    .ok_or(SnapshotUnreadable::UnlistedEntry(kind.0))?,
                            );
                        }
                        Ok(entries)
                    };
                    let read = read();
                    if complete {
                        note_snapshot(profile, read.as_ref().err().copied());
                    }
                    done(read.ok());
                    Ok(())
                }),
            );
            // SAFETY: a live human profile on its owning apartment.
            if unsafe { native.GetNonDefaultPermissionSettings(&handler) }.is_err() {
                if let Some(done) = slot.take() {
                    if complete {
                        note_snapshot(profile, Some(SnapshotUnreadable::CallRefused));
                    }
                    done(None);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (profile, complete);
            done(None);
        }
    }

    pub(crate) fn set_site_permission(
        &mut self,
        profile: ProfileId,
        origin: PageOrigin,
        kind: SitePermissionKind,
        decision: Option<RememberedPagePermission>,
        done: SitePermissionSetDone,
    ) {
        #[cfg(target_os = "windows")]
        {
            use std::cell::Cell;
            use std::rc::Rc;
            let Some(kind) = native_kind(kind) else {
                return done(false);
            };
            let Some((native, page)) = self.human_profile(profile, false) else {
                return done(false);
            };
            let done = Self::after_answer(page, done);
            let slot = Rc::new(Cell::new(Some(done)));
            let callback = slot.clone();
            let handler =
                webview2_com::SetPermissionStateCompletedHandler::create(Box::new(move |status| {
                    if let Some(done) = callback.take() {
                        done(status.is_ok());
                    }
                    Ok(())
                }));
            let origin = windows::core::HSTRING::from(origin.as_str());
            // SAFETY: a live human profile on its owning apartment; the
            // origin string outlives the call.
            if unsafe { native.SetPermissionState(kind, &origin, native_state(decision), &handler) }
                .is_err()
            {
                if let Some(done) = slot.take() {
                    done(false);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (profile, origin, kind, decision);
            done(false);
        }
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    fn every_listed_kind_maps_both_ways_and_others_do_not() {
        for (kind, native) in KINDS {
            assert_eq!(native_kind(kind), Some(native));
            assert_eq!(site_kind(native), Some(kind));
        }
        assert_eq!(native_kind(SitePermissionKind::Popups), None);
        assert_eq!(
            site_kind(webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE),
            None
        );
    }

    #[test]
    fn states_map_to_decisions_and_default_forgets() {
        for value in [
            Some(RememberedPagePermission::Allow),
            Some(RememberedPagePermission::Deny),
        ] {
            assert_eq!(decision(native_state(value)), value);
        }
        assert_eq!(native_state(None), COREWEBVIEW2_PERMISSION_STATE_DEFAULT);
        assert_eq!(decision(COREWEBVIEW2_PERMISSION_STATE_DEFAULT), None);
    }

    // Fork (T-772): an extension's own notification entry once made the sleep
    // gate's read unreadable, so no tab of the profile ever slept.
    #[test]
    fn only_an_entry_that_could_name_a_page_can_make_a_snapshot_unreadable() {
        let allow = COREWEBVIEW2_PERMISSION_STATE_ALLOW;
        assert!(could_name_a_page(Some("https://mail.example/"), allow));
        assert!(could_name_a_page(
            Some("https://mail.example/"),
            COREWEBVIEW2_PERMISSION_STATE_DENY
        ));
        for origin in [
            Some("chrome-extension://nngceckbapebfimnlniiiahkandclblb/"),
            Some("file:///C:/"),
            Some("not an origin"),
            None,
        ] {
            assert!(!could_name_a_page(origin, allow), "{origin:?}");
        }
        assert!(!could_name_a_page(
            Some("https://mail.example/"),
            COREWEBVIEW2_PERMISSION_STATE_DEFAULT
        ));
        // Such an entry is left out of a complete read instead of failing it.
        let extension = "chrome-extension://nngceckbapebfimnlniiiahkandclblb/";
        let kind = COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS;
        let known = site_kind(kind).is_some() && could_name_a_page(Some(extension), allow);
        assert_eq!(
            snapshot_entry(true, known, listed(extension, kind, allow)),
            Some(None)
        );
    }

    #[test]
    fn listed_origins_are_canonical_and_default_states_are_left_out() {
        let entry = listed(
            "https://Meet.Example/",
            COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        )
        .unwrap();
        assert_eq!(entry.origin.as_str(), "https://meet.example");
        assert_eq!(entry.kind, SitePermissionKind::Camera);
        assert_eq!(entry.decision, RememberedPagePermission::Allow);
        assert!(listed(
            "https://meet.example/",
            COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_STATE_DEFAULT
        )
        .is_none());
        assert!(listed(
            "file:///C:/",
            COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_STATE_DENY
        )
        .is_none());
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    #[test]
    fn filtering_or_truncation_cannot_establish_a_complete_negative_snapshot() {
        let over = zephium_core::permissions::MAX_SITE_PERMISSIONS as u32 + 1;
        assert!(
            permission_read_limit(over, true).is_none(),
            "native Count is checked before unsupported rows are filtered"
        );
        assert_eq!(
            permission_read_limit(over, false),
            Some(over),
            "UI may still list a partial page"
        );
        let missing_collection: Option<Vec<()>> = None;
        assert!(
            snapshot_entry(true, true, missing_collection).is_none(),
            "a successful callback without a collection is unavailable"
        );
        assert!(
            snapshot_entry::<()>(true, true, None).is_none(),
            "missing native collection or malformed known row cannot imply complete negative proof"
        );
        assert_eq!(snapshot_entry::<()>(false, true, None), Some(None));
        assert_eq!(snapshot_entry::<()>(true, false, None), Some(None));
        assert_eq!(snapshot_entry(true, true, Some(7)), Some(Some(7)));
    }

    // Fork (T-772)
    #[test]
    fn an_unreadable_snapshot_stage_is_logged_once_per_change() {
        let mut last = std::collections::HashMap::new();
        let (one, two) = (ProfileId::from(1), ProfileId::from(2));
        let refused = Some(SnapshotUnreadable::CallRefused);
        assert_eq!(
            snapshot_note(&mut last, one, refused).as_deref(),
            Some("site-permissions: snapshot unreadable (call refused)")
        );
        assert_eq!(
            snapshot_note(&mut last, one, refused),
            None,
            "repeat stays quiet"
        );
        assert!(
            snapshot_note(&mut last, two, refused).is_some(),
            "another profile has its own note"
        );
        assert_eq!(
            snapshot_note(&mut last, one, Some(SnapshotUnreadable::UnlistedEntry(5))).as_deref(),
            Some("site-permissions: snapshot unreadable (unlisted entry of known kind 5)")
        );
        assert_eq!(
            snapshot_note(&mut last, one, None),
            None,
            "a readable snapshot is quiet"
        );
        assert!(
            snapshot_note(&mut last, one, Some(SnapshotUnreadable::UnlistedEntry(5))).is_some(),
            "the same stage after a readable snapshot is a change"
        );
        for id in 3..200u128 {
            snapshot_note(&mut last, ProfileId::from(id), refused);
        }
        assert!(last.len() <= 64);
        let words: Vec<String> = [
            SnapshotUnreadable::NoProfile,
            SnapshotUnreadable::CallRefused,
            SnapshotUnreadable::StatusError,
            SnapshotUnreadable::NoCollection,
            SnapshotUnreadable::NativeError,
            SnapshotUnreadable::TooManyEntries,
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        assert_eq!(
            words,
            [
                "no profile",
                "call refused",
                "status error",
                "no collection",
                "native read error",
                "too many entries"
            ]
        );
    }
}
