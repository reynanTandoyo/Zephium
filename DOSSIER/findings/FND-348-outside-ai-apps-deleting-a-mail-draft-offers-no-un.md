<!-- dossier-format: 1 -->
# FND-348 · Outside AI apps: deleting a mail draft offers no Undo in the activity list

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1431
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

Outside AI apps: deleting a mail draft offers no Undo in the activity list. desktop/src/mcp_server/undo.rs tabs() does not turn UndoAction::MovedMail into a stored undo, and mail_draft_delete reports its move only there.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: draft deleted through the test app: no Undo in the activity row
