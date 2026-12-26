<!-- dossier-format: 1 -->
# FND-327 · Ask Zephium: the closed website chip comes back after every message and tab chan

- kind: finding
- status: approved
- created: 2026-12-26T19:36:17+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T19:36:17+01:00 by reynan
- valid-from: 2026-12-26T19:36:17+01:00
- task: T-1277
- topic: modes
- history: 2026-12-26T19:36:17+01:00 reynan via reynan-claude: created
- history: 2026-12-26T19:36:17+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium: the closed website chip comes back after every message and tab change, because pageOff is reset in send() and follow()

## Evidence

reynan, hand check 2026-12-26; assist-session.svelte.ts
