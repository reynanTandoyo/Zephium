//! Fork-owned (T-151 / DEC-007): one-time non-destructive copy of saved Mail,
//! Calendar and OAuth secrets into the per-identity Windows Credential Manager
//! namespace for `app.zephium.custom`. Plain entries are left in place so
//! `app.zephium.dev` (which keeps plain target names after upstream `0d2bf70d1`)
//! retains its own secrets.

#[cfg(windows)]
use crate::windows::{list_in, present, read_in, write};
#[cfg(any(windows, test))]
use crate::windows_target::TargetNamespace;
use crate::VaultError;

const CUSTOM_IDENTITY: &str = "app.zephium.custom";
#[cfg(any(windows, test))]
const LEGACY_IDENTITY: &str = "app.zephium";

const FORK_PREFIXES: &[&str] = &[
    "app.zephium.mail|",
    "app.zephium.calendar|",
    "app.zephium.oauth|",
];

/// Only `app.zephium.custom` copies plain legacy fork secrets into its isolated
/// namespace.
pub(crate) fn should_adopt(identifier: &str) -> bool {
    identifier == CUSTOM_IDENTITY
}

/// `true` only for the three fork-owned secret prefixes (including OAuth chunk
/// entries under `app.zephium.oauth|`). AI keys, MCP secrets and account
/// entries are never copied.
pub(crate) fn is_fork_target(target: &str) -> bool {
    FORK_PREFIXES
        .iter()
        .any(|prefix| target.starts_with(prefix))
}

#[cfg(any(windows, test))]
use zeroize::Zeroizing;

#[cfg(any(windows, test))]
fn copy_missing_fork_secrets_with(
    mut list: impl FnMut(&str) -> Result<Vec<String>, VaultError>,
    mut is_present: impl FnMut(&str) -> Result<bool, VaultError>,
    mut read: impl FnMut(&str) -> Result<Zeroizing<Vec<u8>>, VaultError>,
    mut write: impl FnMut(&str, &[u8]) -> Result<(), VaultError>,
) -> Result<usize, VaultError> {
    let mut copied = 0usize;
    for prefix in FORK_PREFIXES {
        for target in list(prefix)? {
            if !is_fork_target(&target) || is_present(&target)? {
                continue;
            }
            let bytes = read(&target)?;
            write(&target, &bytes)?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Copies any plain-named Mail, Calendar and OAuth credentials into the active
/// `app.zephium.custom` namespace when absent there, leaving every plain entry
/// untouched so `app.zephium.dev` keeps its secrets.
#[cfg(windows)]
pub fn copy_legacy_fork_secrets(identifier: &str) -> Result<usize, VaultError> {
    if !should_adopt(identifier) {
        return Ok(0);
    }
    let _turn = crate::turn()?;
    let legacy = TargetNamespace::new(LEGACY_IDENTITY)?;
    copy_missing_fork_secrets_with(
        |prefix| list_in(&legacy, prefix),
        present,
        |target| read_in(&legacy, target),
        write,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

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
    fn target_mapping_copies_plain_custom_secrets_into_build_namespace() {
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

    #[test]
    fn copies_missing_fork_entries_skips_present_and_never_deletes_legacy() {
        let mut legacy = BTreeMap::from([
            ("app.zephium.mail|m1".to_string(), b"mail-secret".to_vec()),
            (
                "app.zephium.calendar|c1".to_string(),
                b"cal-secret".to_vec(),
            ),
            (
                "app.zephium.oauth|o1|0|0".to_string(),
                b"oauth-chunk".to_vec(),
            ),
            ("app.zephium.ai|openai".to_string(), b"ai-secret".to_vec()),
        ]);
        let legacy_snapshot = legacy.clone();
        let custom = RefCell::new(BTreeMap::from([(
            "app.zephium.calendar|c1".to_string(),
            b"already-in-custom".to_vec(),
        )]));

        let copied = copy_missing_fork_secrets_with(
            |prefix| {
                Ok(legacy
                    .keys()
                    .filter(|key| key.starts_with(prefix))
                    .cloned()
                    .collect())
            },
            |target| Ok(custom.borrow().contains_key(target)),
            |target| {
                legacy
                    .get(target)
                    .cloned()
                    .map(Zeroizing::new)
                    .ok_or(VaultError::Missing)
            },
            |target, bytes| {
                custom
                    .borrow_mut()
                    .insert(target.to_string(), bytes.to_vec());
                Ok(())
            },
        )
        .unwrap();

        let custom = custom.into_inner();

        assert_eq!(copied, 2);
        assert_eq!(
            custom.get("app.zephium.mail|m1"),
            Some(&b"mail-secret".to_vec())
        );
        assert_eq!(
            custom.get("app.zephium.calendar|c1"),
            Some(&b"already-in-custom".to_vec())
        );
        assert_eq!(
            custom.get("app.zephium.oauth|o1|0|0"),
            Some(&b"oauth-chunk".to_vec())
        );
        assert!(!custom.contains_key("app.zephium.ai|openai"));
        // Every plain entry remains untouched for app.zephium.dev.
        assert_eq!(legacy, legacy_snapshot);
        let _ = &mut legacy;
    }
}
