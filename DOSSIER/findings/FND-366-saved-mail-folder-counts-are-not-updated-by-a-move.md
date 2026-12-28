<!-- dossier-format: 1 -->
# FND-366 · Saved mail folder counts are not updated by a move or a delete, only by a full f

- kind: finding
- status: approved
- created: 2026-12-28T22:30:07+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T22:30:07+01:00 by reynan
- valid-from: 2026-12-28T22:30:07+01:00
- task: T-1454
- topic: mail
- history: 2026-12-28T22:30:07+01:00 reynan via reynan-claude: created
- history: 2026-12-28T22:30:07+01:00 reynan via reynan-claude: approved

## Observation

Saved mail folder counts are not updated by a move or a delete, only by a full folder refresh; the AI folder list reads the saved counts

## Evidence

Live check ask-long.mjs, twice on 2026-12-28: folder list said 0 messages for a folder with 16 mails; mail_list right after returned 16
