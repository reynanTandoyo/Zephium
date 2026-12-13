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
- history: 2026-12-12T22:33:46+01:00 reynan via reynan-claude: changed — section Observation, section Evidence

## Observation

Fork-only crates/zephium-app/src/shell/extension_titles.rs (chrome-extension tabs named by page title or extension name). Upstream edits: crates/zephium-app/src/shell/webext.rs, shell/mod.rs, lib.rs, diagnostics.rs (set_diagnostic_sink), engine_events.rs and extension_actions.rs (refusal logged once per new reason), crates/zephium-webext/src/windows/worker-compat.js and windows.rs (windows.create matched to the popout tab, access revision hash), crates/zephium-engine/src/host/page_open.rs (no 'Pop-up blocked' for it). T-796: fork-only crates/zephium-app/src/shell/extension_popouts.rs (and tests) gives a passkey/unlock popout opened as a tab its own synthetic window (ids from 2000000000 in worker-compat.js) so closing it rejects the page's request instead of hanging; access revision pin windows-ac00b527698e1be36fe5d42eaa7413bd. Upstream edits: shell/tabs.rs, shell/mod.rs, shell/tests/mod.rs, crates/zephium-webext windows.rs and worker-compat.js.

## Evidence

Commits on fix/batch16 (2026-12-11/12); T-796 commit c7d1668f9, merge a0e204dc3 on fix/batch17.
