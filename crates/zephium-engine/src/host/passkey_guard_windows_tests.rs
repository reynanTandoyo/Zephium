//! Fork (T-780, DEC-082): the Windows guard that keeps WebAuthn off WebView2's
//! own Windows passkey dialog, leaving passkeys to the password manager.

use super::*;
use zephium_core::ids::ProfileId;

#[test]
fn windows_native_passkey_guard_behaviour() {
    // The behaviour tests run the guard, the passkey-upgrade guard beneath it
    // and a reduction of Bitwarden's page script in one page world.
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/host/passkey_guard_windows.test.mjs"
    );
    let output = std::process::Command::new("node")
        .arg(script)
        .arg(WINDOWS_PASSKEY_UPGRADE_GUARD_JS)
        .output()
        .expect("Node runs the native passkey guard regression");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn native_passkey_guard_is_windows_only_and_installed_under_page_and_extension_scripts() {
    let scripts =
        UserContentRegistry::default().scripts_for(Partition::Persistent(ProfileId::from(17)));
    let position = |source: &str| {
        scripts
            .iter()
            .position(|script| script.source.as_ref() == source)
    };
    let guard = position(WINDOWS_NATIVE_PASSKEY_GUARD_JS);
    if cfg!(target_os = "windows") {
        let index = guard.expect("Windows content installs the native passkey guard");
        let script = &scripts[index];
        assert_eq!(script.owner, ScriptOwner::Builtin);
        assert_eq!(script.run_at, RunAt::DocumentStart);
        assert_eq!(script.world, World::Page);
        assert!(script.all_frames, "every frame that may use WebAuthn");
        assert_eq!(script.matches, MatchSet::all_urls());
        assert!(is_protected_builtin_id(script.id));
        // It wraps the upgrade guard, and every caller-owned script comes later.
        let upgrade = position(WINDOWS_PASSKEY_UPGRADE_GUARD_JS)
            .expect("Windows content installs the passkey-upgrade guard");
        assert!(upgrade < index);
        assert!(index < PROTECTED_SCRIPT_SPECS.len());
    } else {
        assert!(guard.is_none());
    }
}

#[test]
fn native_passkey_guard_source_keeps_its_tamper_resistant_shape() {
    let source = WINDOWS_NATIVE_PASSKEY_GUARD_JS;
    // Intrinsics are captured before any page script can replace them.
    for captured in [
        "const apply = Reflect.apply;",
        "const read = Reflect.get;",
        "const NativeProxy = Proxy;",
        "const NativePromise = Promise;",
        "const Exception = DOMException;",
    ] {
        assert!(source.contains(captured), "missing capture: {captured}");
    }
    for member in [
        "guard('get', true);",
        "guard('create', false);",
        "'isUserVerifyingPlatformAuthenticatorAvailable'",
    ] {
        assert!(source.contains(member), "missing guarded member: {member}");
    }
    assert!(source.contains("'NotAllowedError'"));
    // Conditional mediation must stay available for the manager's autofill.
    assert!(!source.contains("isConditionalMediationAvailable'"));
}
