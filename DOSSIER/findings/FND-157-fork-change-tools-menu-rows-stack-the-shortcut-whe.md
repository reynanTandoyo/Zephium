<!-- dossier-format: 1 -->
# FND-157 · Fork change: Tools menu rows stack the shortcut when the sidebar is narrow (T-784)

- kind: finding
- status: approved
- created: 2026-12-12T22:34:03+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T22:34:03+01:00 by reynan
- valid-from: 2026-12-12T22:34:03+01:00
- task: T-784
- topic: upstream-sync
- history: 2026-12-12T22:34:03+01:00 reynan via reynan-claude: created
- history: 2026-12-12T22:34:03+01:00 reynan via reynan-claude: approved

## Observation

Upstream edit: frame ToolShelf.svelte measures whether every name and shortcut fit side by side within the sidebar width; if not, every row puts its shortcut under its name (one row height, names wrap, never cut). The menu cannot grow past the sidebar because the page is a native window over the chrome on Windows. Tests: ToolShelfWindows.component.test.ts, ToolShelf.component.test.ts names() helper.

## Evidence

Commit 76833be58, merge 191f879e8 on fix/batch17, 2026-12-12.
