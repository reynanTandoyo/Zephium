<!-- dossier-format: 1 -->
# FND-078 · Fork change: WebView2 password saving off (T-208, DEC-021)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-208
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: WebView2 password saving off (T-208, DEC-021)

`crates/zephium-engine/src/host/construction.rs`: the fork's `SetIsPasswordAutosaveEnabled(true)` / `SetIsGeneralAutofillEnabled(true)` block for non-private tabs is removed, so `platform/windows/mod.rs` `configure()` (both false, verified for every view) is the only authority. Guard test `webview2_password_saving_and_autofill_are_never_enabled` in `host/tests/mod.rs`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
