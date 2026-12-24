<!-- dossier-format: 1 -->
# FND-254 · calendar_respond cannot be used by an outside AI app: nothing offered to it make

- kind: finding
- status: approved
- created: 2026-12-24T18:25:58+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T18:25:58+01:00 by reynan
- valid-from: 2026-12-24T18:25:58+01:00
- task: T-1084
- topic: ai-apps
- history: 2026-12-24T18:25:58+01:00 reynan via reynan-claude: created
- history: 2026-12-24T18:25:58+01:00 reynan via reynan-claude: approved

## Observation

calendar_respond cannot be used by an outside AI app: nothing offered to it makes an invitation_id (only Zephium's own window commands do). Ask Zephium has the same gap.

## Evidence

Code read on 2026-12-24: remember_invitation in desktop/src/calendar.rs is called only from calendar_invitation_parse; task T-1173 adds a read tool.
