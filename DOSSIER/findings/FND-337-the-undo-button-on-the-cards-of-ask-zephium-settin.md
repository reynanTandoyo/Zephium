<!-- dossier-format: 1 -->
# FND-337 · The Undo button on the cards of Ask Zephium (settings, bookmarks, notes, tasks,

- kind: finding
- status: approved
- created: 2026-12-27T19:37:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T19:37:16+01:00 by reynan
- valid-from: 2026-12-27T19:37:16+01:00
- task: T-1308
- topic: ai-apps
- history: 2026-12-27T19:37:16+01:00 reynan via reynan-claude: created
- history: 2026-12-27T19:37:16+01:00 reynan via reynan-claude: approved

## Observation

The Undo button on the cards of Ask Zephium (settings, bookmarks, notes, tasks, tabs) has no effect: assist_undo_change always returns false and no tool records how to undo

## Evidence

desktop/src/assist_v2.rs assist_undo_change, read 2026-12-27; record_undo has no caller
