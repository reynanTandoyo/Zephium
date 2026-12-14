<!-- dossier-format: 1 -->
# FND-179 · Frame localStorage does not survive a Zephium restart

- kind: finding
- status: approved
- created: 2026-12-14T03:33:39+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T03:33:39+01:00 by reynan
- valid-from: 2026-12-14T03:33:39+01:00
- task: T-936
- topic: modes
- history: 2026-12-14T03:33:39+01:00 reynan via reynan-claude: created
- history: 2026-12-14T03:33:39+01:00 reynan via reynan-claude: approved

## Observation

The privileged frame WebView2 gets a new user-data folder (RuntimeGeneration, desktop/src/privileged_runtime_windows.rs) on every run, so anything the frame keeps in localStorage lasts one run only. Mail rail Hide tabs and Hide extensions and Essentials came back after a restart. Choices meant to last must go through a native preference (crates/zephium-core/src/preferences.rs).

## Evidence

Live QA 2026-12-14 on installed fix/batch18 build
