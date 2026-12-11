<!-- dossier-format: 1 -->
# FND-127 · Fork change: Extension pages that ask for a window open as shell tabs on Windows (T-650)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-650
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork changed: crates/zephium-engine/src/host/page_open.rs (open_native_tab routes extension document URLs to EngineEvent::NewWindowRequested and denies the native window; helper extension_page_opens_as_shell_tab with a test) and crates/zephium-engine/src/host/webext_windows.rs (open_windows_extension_tab, same routing). Keep both on merge.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
