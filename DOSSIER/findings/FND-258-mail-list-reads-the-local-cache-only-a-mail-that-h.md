<!-- dossier-format: 1 -->
# FND-258 · mail_list reads the local cache only. A mail that had arrived stayed invisible t

- kind: finding
- status: approved
- created: 2026-12-24T19:42:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T19:42:21+01:00 by reynan
- valid-from: 2026-12-24T19:42:21+01:00
- task: T-1176
- topic: ai-apps
- history: 2026-12-24T19:42:21+01:00 reynan via reynan-claude: created
- history: 2026-12-24T19:42:21+01:00 reynan via reynan-claude: approved

## Observation

mail_list reads the local cache only. A mail that had arrived stayed invisible to the AI app for 90 seconds, until Zephium's own mail view loaded the folder.

## Evidence

Batch 34 live check, 2026-12-24, installed build 10f50961. The mail was in the inbox once as soon as the frame called mail_messages.
