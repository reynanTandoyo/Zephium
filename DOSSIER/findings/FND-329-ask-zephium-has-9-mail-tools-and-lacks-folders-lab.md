<!-- dossier-format: 1 -->
# FND-329 · Ask Zephium has 9 mail tools and lacks folders, labels, replies, guests, tab groups and Spaces

- kind: finding
- status: approved
- created: 2026-12-26T19:39:40+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T19:39:40+01:00 by reynan
- valid-from: 2026-12-26T19:39:40+01:00
- task: T-1280
- topic: ai-apps
- history: 2026-12-26T19:39:40+01:00 reynan via reynan-claude: created
- history: 2026-12-26T19:39:40+01:00 reynan via reynan-claude: approved
- history: 2026-12-26T19:39:51+01:00 reynan via reynan-claude: changed — section Observation
- history: 2026-12-26T19:39:51+01:00 reynan via reynan-claude: changed — field title
- history: 2026-12-26T19:39:59+01:00 reynan via reynan-claude: changed — field title
- history: 2026-12-26T19:40:04+01:00 reynan via reynan-claude: changed — title

## Observation

AI tools against the interface: Ask Zephium has 9 mail tools; missing are accounts, folders, folder lists, copy, labels, folder changes, snooze, drafts, reply, forward, attachments, send later, contacts, rules and server search. Calendar tools refuse guests and repeating events. Browser tools lack tab groups, pins, Essentials, Spaces, bookmark folders and download control. The two AI connections have different tool sets

## Evidence

desktop/src/assist_tools, desktop/src/mcp_server/catalog.rs, crates/zephium-page-assist/src/actions.rs against bindings.ts, read at 2026-12-26
