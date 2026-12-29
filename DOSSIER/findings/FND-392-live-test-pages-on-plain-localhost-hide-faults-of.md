<!-- dossier-format: 1 -->
# FND-392 · Live test pages on plain localhost hide faults of the block lists

- kind: finding
- status: approved
- created: 2026-12-29T16:51:20+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T16:51:20+01:00 by reynan
- valid-from: 2026-12-29T16:51:20+01:00
- task: T-1573
- topic: testing
- history: 2026-12-29T16:51:20+01:00 reynan via reynan-claude: created
- history: 2026-12-29T16:51:20+01:00 reynan via reynan-claude: approved

## Observation

The lists switch general hiding off for localhost and 127.0.0.1, so the checklist passed while banners on other addresses were only hidden. qa.localhost behaves like a website. AdGuard for Windows does not touch pages of this computer.
