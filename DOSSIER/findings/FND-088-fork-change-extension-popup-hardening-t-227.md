<!-- dossier-format: 1 -->
# FND-088 · Fork change: Extension popup hardening (T-227)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-227
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Extension popup hardening (T-227)

`crates/zephium-engine/src/host/webext_windows_popup.rs` (`close` only posts `WM_RETIRE_POPUP`; `retire` runs from the window procedure; test `deactivation_and_close_requests_retire_from_the_message_loop`), `crates/zephium-app/src/shell/extension_actions.rs` (pending invocations expire after 30 s via `expire_stale_invocations`, run from `retry_extension_actions`), and in `vendor/wry/src/webview2/mod.rs` `wait_with_pump_until` with `CONTROLLER_CREATION_TIMEOUT` (30 s) replacing the unbounded `wait_with_pump` in `create_controller` (inside the existing "WebView2 staged construction and teardown" patch set of `vendor/wry/FORK.toml`). The cause of the user's Bitwarden Open freeze is not confirmed; these remove the freeze paths found by reading

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
