<!-- dossier-format: 1 -->
# FND-352 · Ask Zephium: its answer is cut off when it opens the Calendar

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1435
- topic: ai-apps
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium: its answer is cut off when it opens the Calendar. Something calls Stop when the view changes. Find who does.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: diagnostics log: end cancelled reason=Stopped 45 ms after app_open
