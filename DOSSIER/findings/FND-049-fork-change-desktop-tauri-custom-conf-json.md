<!-- dossier-format: 1 -->
# FND-049 · Fork change: desktop/tauri.custom.conf.json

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

What the fork owns or changed: `desktop/tauri.custom.conf.json`

"Zephium Custom" identity (`app.zephium.custom`), updater pointed at this fork, NSIS-only bundle; upstream (`17079585a`) runs the updater only for `app.zephium`, so Zephium Custom shows updates as unsupported

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
