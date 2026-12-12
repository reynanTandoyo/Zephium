<!-- dossier-format: 1 -->
# FND-141 · Fork change: Extension tab names, popout windows and toolbar log (T-763, T-769, T-770)

- kind: finding
- status: approved
- created: 2026-12-12T02:09:01+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T02:09:01+01:00 by reynan
- valid-from: 2026-12-12T02:09:01+01:00
- task: T-769
- topic: upstream-sync
- history: 2026-12-12T02:09:01+01:00 reynan via reynan-claude: created
- history: 2026-12-12T02:09:01+01:00 reynan via reynan-claude: approved

## Observation

Fork-only crates/zephium-app/src/shell/extension_titles.rs (chrome-extension tabs named by page title or extension name). Upstream edits: crates/zephium-app/src/shell/webext.rs, shell/mod.rs, lib.rs, diagnostics.rs (set_diagnostic_sink), engine_events.rs and extension_actions.rs (refusal logged once per new reason), crates/zephium-webext/src/windows/worker-compat.js and windows.rs (windows.create matched to the popout tab, access revision hash), crates/zephium-engine/src/host/page_open.rs (no 'Pop-up blocked' for it).

## Evidence

Commits on fix/batch16 (2026-12-11/12); current file list from git diff --name-status upstream/main...HEAD.
