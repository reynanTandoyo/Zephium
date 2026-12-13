<!-- dossier-format: 1 -->
# FND-146 · Fork change: Windows passkeys only through the password manager (T-780, DEC-082)

- kind: finding
- status: approved
- created: 2026-12-12T14:25:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T14:25:07+01:00 by reynan
- valid-from: 2026-12-12T14:25:07+01:00
- task: T-780
- topic: upstream-sync
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: created
- history: 2026-12-12T14:25:07+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: crates/zephium-engine/src/host/passkey_guard_windows.js (page-world document-start guard, all frames, Windows only), passkey_guard_windows.test.mjs and passkey_guard_windows_tests.rs. Upstream edit: crates/zephium-engine/src/host/scripts.rs (WINDOWS_NATIVE_PASSKEY_GUARD_JS constant, PROTECTED_SCRIPT_SPECS size and builtin id 8 placed right after the upgrade guard id 7, #[path] test module). Merge note: id 8 must stay after id 7 and before extension content scripts.

## Evidence

Commit 003a7a6ec on fix/batch17 (2026-12-12).
