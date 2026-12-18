<!-- dossier-format: 1 -->
# FND-239 · FND-043 Chromium-connection loss hit the mail component folder twice in batch 30

- kind: finding
- status: approved
- created: 2026-12-18T15:19:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T15:19:27+01:00 by reynan
- valid-from: 2026-12-18T15:19:27+01:00
- topic: testing
- history: 2026-12-18T15:19:27+01:00 reynan via reynan-claude: created
- history: 2026-12-18T15:19:27+01:00 reynan via reynan-claude: approved

## Observation

Batch 30 TEST: 'Browser connection was closed while running tests' in src/features/mail (43 files) on runs 1 and 3, different files each time (MessageListPartial, MessageListSearchProgress); all executed tests passed; a lone rerun of the folder passed.
