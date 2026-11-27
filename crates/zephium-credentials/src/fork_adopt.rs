//! Fork-owned (T-151 / DEC-007): one-time carry-over of saved Mail, Calendar
//! and OAuth secrets into the per-identity Windows Credential Manager namespace
//! for `app.zephium.custom`.

#[cfg(windows)]
use crate::windows::{delete_in, list_in, present, read_in, write};
use crate::windows_target::TargetNamespace;
#[cfg(windows)]
use crate::VaultError;

const CUSTOM_IDENTITY: &str = "app.zephium.custom";
const LEGACY_IDENTITY: &str = "app.zephium";

const FORK_PREFIXES: &[&str] = &[
    "app.zephium.mail|",
    "app.zephium.calendar|",
    "app.zephium.oauth|",
];

/// Only `app.zephium.custom` adopts plain legacy fork secrets into its isolated
/// namespace.
pub(crate) fn should_adopt(identifier: &str) -> bool {
    identifier == CUSTOM_IDENTITY
}

/// `true` only for the three fork-owned secret prefixes (including OAuth chunk
/// entries under `app.zephium.oauth|`). AI keys, MCP secrets and account
/// entries are never adopted.
pub(crate) fn is_fork_target(target: &str) -> bool {
    FORK_PREFIXES
        .iter()
        .any(|prefix| target.starts_with(prefix))
}

/// Moves any plain-named Mail, Calendar and OAuth credentials into the active
/// `app.zephium.custom` namespace if absent there, deleting each plain entry
/// only after the namespaced write succeeds.
#[cfg(windows)]
pub fn adopt_custom_vault(identifier: &str) -> Result<usize, VaultError> {
    if !should_adopt(identifier) {
        return Ok(0);
    }
    let _turn = crate::turn()?;
    let legacy = TargetNamespace::new(LEGACY_IDENTITY)?;
    let mut moved = 0usize;
    for prefix in FORK_PREFIXES {
        for target in list_in(&legacy, prefix)? {
            if !is_fork_target(&target) {
                continue;
            }
            if present(&target)? {
                continue;
            }
            let bytes = read_in(&legacy, &target)?;
            write(&target, &bytes)?;
            delete_in(&legacy, &target)?;
            moved += 1;
        }
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_custom_identity_adopts_legacy_fork_vault() {
        assert!(should_adopt("app.zephium.custom"));
        assert!(!should_adopt("app.zephium"));
        assert!(!should_adopt("app.zephium.dev"));
        assert!(!should_adopt("app.zephium.work-qa"));
    }

    #[test]
    fn prefix_filter_accepts_only_mail_calendar_and_oauth_targets() {
        for target in [
            "app.zephium.mail|acc-1",
            "app.zephium.calendar|cal-1",
            "app.zephium.oauth|oa-1",
            "app.zephium.oauth|oa-1|0|0",
        ] {
            assert!(is_fork_target(target), "expected accept for {target}");
        }
        for target in [
            "app.zephium.account",
            "app.zephium.account|https://api.zephium.app",
            "app.zephium.ai|openai",
            "app.zephium.mcp|server",
            "app.zephium.mail",
            "app.zephium.mail-cache|key",
            "app.zephium-build/61/app.zephium.mail|acc-1",
        ] {
            assert!(!is_fork_target(target), "expected reject for {target}");
        }
    }

    #[test]
    fn target_mapping_moves_plain_custom_secrets_into_build_namespace() {
        let legacy = TargetNamespace::new(LEGACY_IDENTITY).unwrap();
        let custom = TargetNamespace::new(CUSTOM_IDENTITY).unwrap();
        let target = "app.zephium.oauth|acc-1|1|0";
        let plain: Vec<u16> = target.encode_utf16().chain([0]).collect();
        let namespaced: Vec<u16> =
            "app.zephium-build/6170702e7a65706869756d2e637573746f6d/app.zephium.oauth|acc-1|1|0"
                .encode_utf16()
                .chain([0])
                .collect();
        assert_eq!(legacy.wide(target, false).unwrap(), plain);
        assert_eq!(custom.wide(target, false).unwrap(), namespaced);
    }
}
