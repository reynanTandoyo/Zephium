<!-- dossier-format: 1 -->
# FND-259 · calendar_list cuts the event uid to 120 characters. Outlook uids have 140, so ca

- kind: finding
- status: approved
- created: 2026-12-24T19:42:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T19:42:21+01:00 by reynan
- valid-from: 2026-12-24T19:42:21+01:00
- task: T-1177
- topic: ai-apps
- history: 2026-12-24T19:42:21+01:00 reynan via reynan-claude: created
- history: 2026-12-24T19:42:21+01:00 reynan via reynan-claude: approved

## Observation

calendar_list cuts the event uid to 120 characters. Outlook uids have 140, so calendar_update and calendar_delete answer 'not found' for every Outlook event. Ask Zephium has the same bug.

## Evidence

Batch 34 live check, 2026-12-24, installed build 10f50961. The test event had a uid of 140 characters; the listed one had 120.
