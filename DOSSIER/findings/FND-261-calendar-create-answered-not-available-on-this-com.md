<!-- dossier-format: 1 -->
# FND-261 · calendar_create answered 'not available on this computer right now' for 7 of 8 c

- kind: finding
- status: approved
- created: 2026-12-24T19:42:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T19:42:22+01:00 by reynan
- valid-from: 2026-12-24T19:42:22+01:00
- task: T-1179
- topic: ai-apps
- history: 2026-12-24T19:42:22+01:00 reynan via reynan-claude: created
- history: 2026-12-24T19:42:22+01:00 reynan via reynan-claude: approved

## Observation

calendar_create answered 'not available on this computer right now' for 7 of 8 calendars that calendar_calendars calls writable; the eighth worked. The log has no line about it. One known reason: the Google sign-in had expired.

## Evidence

Batch 34 live check, 2026-12-24, installed build 10f50961.
