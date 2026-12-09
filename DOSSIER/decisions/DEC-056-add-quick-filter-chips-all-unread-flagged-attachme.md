<!-- dossier-format: 1 -->
# DEC-056 · Add quick filter chips (All, Unread, Flagged, Attachments) to Mail MessageList

- kind: decision
- status: approved
- created: 2026-12-09T21:49:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:49:16+01:00 by reynan
- valid-from: 2026-12-09T21:49:16+01:00
- topic: mail
- code: frame/src/features/mail/components/MessageList.svelte, frame/src/domain/mail/mail.svelte.ts
- history: 2026-12-09T21:49:16+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:49:16+01:00 reynan via reynan-claude: approved

## Decision

Add compact filter controls under or beside the Mail folder search bar (e.g., All / Unread / Flagged / Attachments) to filter the current folder view cleanly.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849337708_057a5dc1.png): Inbox currently only has text search ('Search this folder') and lacks one-click filter options.
