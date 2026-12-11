<!-- dossier-format: 1 -->
# FND-050 · Fork change: NativeApplication::Custom (zephium-private-fs native_storage.rs) and its mapping in zephium-store windows_w...

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: `NativeApplication::Custom` (`zephium-private-fs` native_storage.rs) and its mapping in `zephium-store` `windows_work_storage.rs`

Windows storage only admits listed identities. Without this entry "Zephium Custom" fails at startup with "private filesystem path or node is unsafe". A new identity must be added here too

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
