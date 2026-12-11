<!-- dossier-format: 1 -->
# FND-055 · Fork change: crates/zephium-credentials/src/fork_adopt.rs (T-151)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-151
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: `crates/zephium-credentials/src/fork_adopt.rs` (T-151)

Windows-only one-time non-destructive copy (`copy_legacy_fork_secrets`, guarded by app setting `vault.adopted`) of `app.zephium.mail\|`, `app.zephium.calendar\|` and `app.zephium.oauth\|` (and chunk entries) into the `app.zephium.custom` per-identity vault namespace (`0d2bf70d1`), leaving plain entries untouched for `app.zephium.dev`; called from `desktop/src/lib.rs` after `set_windows_identity` and before `calendar::install`/`mail::install`. `legacy_vault.rs` removed (T-152)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
