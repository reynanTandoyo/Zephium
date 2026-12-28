<!-- dossier-format: 1 -->
# FND-364 · Ask Zephium hangs in long answers: a reply holds at most 24 blocks (MAX_BLOCKS);

- kind: finding
- status: approved
- created: 2026-12-28T19:51:10+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T19:51:10+01:00 by reynan
- valid-from: 2026-12-28T19:51:10+01:00
- task: T-1443
- topic: ai-apps
- history: 2026-12-28T19:51:10+01:00 reynan via reynan-claude: created
- history: 2026-12-28T19:51:10+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium hangs in long answers: a reply holds at most 24 blocks (MAX_BLOCKS); the next approval card is dropped silently and the AI waits for it without a time limit. Seen twice in the log on 2026-12-28 (replies 30 and 32, both at 24 blocks). Texts and cards after the 24th are lost too.
