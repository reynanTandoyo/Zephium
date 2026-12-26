//! Fork (T-1242): the person's default answer for each thing a website may ask
//! for, from Settings > Websites. WebView2 never raises the request when it
//! holds a saved decision for the website, so a decision for one website always
//! comes before these.

use std::sync::atomic::{AtomicU8, Ordering};

use wry::{PermissionKind, PermissionResponse};

/// What a website gets when nothing was decided for it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DefaultPermission {
    Allow,
    #[default]
    Ask,
    Never,
}

/// The kinds with a default, by the name their setting ends with.
const KINDS: [(&str, PermissionKind); 9] = [
    ("camera", PermissionKind::Camera),
    ("microphone", PermissionKind::Microphone),
    ("geolocation", PermissionKind::Geolocation),
    ("notifications", PermissionKind::Notifications),
    ("clipboard_read", PermissionKind::ClipboardRead),
    ("midi", PermissionKind::Midi),
    ("sensors", PermissionKind::Sensors),
    ("local_fonts", PermissionKind::LocalFonts),
    ("automatic_downloads", PermissionKind::AutomaticDownloads),
];

const ASK: u8 = 0;
const ALLOW: u8 = 1;
const NEVER: u8 = 2;

static DEFAULTS: [AtomicU8; KINDS.len()] = [const { AtomicU8::new(ASK) }; KINDS.len()];

/// The names `set_default_permission` knows.
pub fn default_permission_names() -> impl Iterator<Item = &'static str> {
    KINDS.iter().map(|(name, _)| *name)
}

/// Sets the default of the kind called `name`; an unknown name changes nothing.
pub fn set_default_permission(name: &str, choice: DefaultPermission) {
    if let Some(at) = KINDS.iter().position(|(known, _)| *known == name) {
        let stored = match choice {
            DefaultPermission::Allow => ALLOW,
            DefaultPermission::Ask => ASK,
            DefaultPermission::Never => NEVER,
        };
        DEFAULTS[at].store(stored, Ordering::Release);
    }
}

/// The answer for a request of `kind` that would get `answer`. Only a question
/// can be answered by a default: what is refused stays refused. A private
/// window is never allowed anything without asking.
pub(super) fn answered(
    kind: PermissionKind,
    answer: PermissionResponse,
    private: bool,
) -> PermissionResponse {
    let stored = KINDS
        .iter()
        .position(|(_, known)| *known == kind)
        .map_or(ASK, |at| DEFAULTS[at].load(Ordering::Acquire));
    decide(stored, answer, private)
}

/// Whether the person is asked for `kind` when nothing was decided.
#[cfg(target_os = "windows")]
pub(super) fn asks(kind: PermissionKind) -> bool {
    KINDS
        .iter()
        .position(|(_, known)| *known == kind)
        .is_some_and(|at| DEFAULTS[at].load(Ordering::Acquire) == ASK)
}

fn decide(stored: u8, answer: PermissionResponse, private: bool) -> PermissionResponse {
    match (stored, answer) {
        (NEVER, PermissionResponse::Prompt) => PermissionResponse::Deny,
        (ALLOW, PermissionResponse::Prompt) if !private => PermissionResponse::Allow,
        (_, answer) => answer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_permission_answers_only_a_question() {
        use PermissionResponse::{Allow, Deny, Prompt};
        assert_eq!(decide(ASK, Prompt, false), Prompt);
        assert_eq!(decide(NEVER, Prompt, false), Deny);
        assert_eq!(decide(ALLOW, Prompt, false), Allow);
        assert_eq!(decide(ALLOW, Prompt, true), Prompt);
        assert_eq!(decide(NEVER, Prompt, true), Deny);
        for stored in [ASK, ALLOW, NEVER] {
            assert_eq!(decide(stored, Deny, false), Deny);
        }
    }

    #[test]
    fn a_permission_default_is_kept_per_kind() {
        set_default_permission("midi", DefaultPermission::Never);
        set_default_permission("no such kind", DefaultPermission::Allow);
        let ask = PermissionResponse::Prompt;
        assert_eq!(
            answered(PermissionKind::Midi, ask, false),
            PermissionResponse::Deny
        );
        assert_eq!(answered(PermissionKind::Sensors, ask, false), ask);
        set_default_permission("midi", DefaultPermission::Ask);
        assert_eq!(answered(PermissionKind::Midi, ask, false), ask);
        // A kind without a default keeps its answer.
        assert_eq!(answered(PermissionKind::Other, ask, false), ask);
    }
}
