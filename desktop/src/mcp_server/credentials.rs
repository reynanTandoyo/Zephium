//! The per-app keys of outside AI apps in the OS credential store (T-1055).
//! The target is `<identity>.mcp-server.<app id>` and the secret is the key
//! as 64 hex characters. Neither the key nor the target is ever logged.
//! Windows only (DEC-121): elsewhere every call fails.

use zephium_mcp::server::keys::AppKey;

/// Stores the key of `app_id`; `false` when it could not be stored.
// T-1061 (Connect) calls it; until then nothing does.
#[allow(dead_code)]
#[cfg(windows)]
pub(super) fn write_key(identity: &str, app_id: &str, key: &AppKey) -> bool {
    let Some(target) = zephium_mcp::server::keys::credential_target(identity, app_id) else {
        return false;
    };
    let Ok(_turn) = zephium_credentials::turn() else {
        return false;
    };
    let hex = zeroize::Zeroizing::new(key.to_hex());
    zephium_credentials::write(&target, hex.as_bytes()).is_ok()
}

/// The key of `app_id`; `None` when it is missing, unreadable or malformed.
#[cfg(windows)]
pub(super) fn read_key(identity: &str, app_id: &str) -> Option<AppKey> {
    let target = zephium_mcp::server::keys::credential_target(identity, app_id)?;
    let _turn = zephium_credentials::turn().ok()?;
    let bytes = zephium_credentials::read(&target).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    AppKey::from_hex(text)
}

/// Deletes the key of `app_id`; a missing key counts as deleted.
// T-1061 (Disconnect) calls it; until then nothing does.
#[allow(dead_code)]
#[cfg(windows)]
pub(super) fn delete_key(identity: &str, app_id: &str) -> bool {
    let Some(target) = zephium_mcp::server::keys::credential_target(identity, app_id) else {
        return false;
    };
    let Ok(_turn) = zephium_credentials::turn() else {
        return false;
    };
    matches!(
        zephium_credentials::delete(&target),
        Ok(()) | Err(zephium_credentials::VaultError::Missing)
    )
}

// T-1061 (Connect) calls it; until then nothing does.
#[allow(dead_code)]
#[cfg(not(windows))]
pub(super) fn write_key(_identity: &str, _app_id: &str, _key: &AppKey) -> bool {
    false
}

#[cfg(not(windows))]
pub(super) fn read_key(_identity: &str, _app_id: &str) -> Option<AppKey> {
    None
}

// T-1061 (Disconnect) calls it; until then nothing does.
#[allow(dead_code)]
#[cfg(not(windows))]
pub(super) fn delete_key(_identity: &str, _app_id: &str) -> bool {
    false
}
