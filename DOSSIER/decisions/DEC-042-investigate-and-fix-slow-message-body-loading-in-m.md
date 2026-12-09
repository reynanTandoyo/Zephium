<!-- dossier-format: 1 -->
# DEC-042 · Investigate and fix slow message body loading in Mail

- kind: decision
- status: approved
- created: 2026-12-09T20:31:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T20:31:55+01:00 by reynan
- valid-from: 2026-12-09T20:31:55+01:00
- topic: mail
- code: desktop/src/mail.rs, crates/zephium-mail/src/engine.rs, frame/src/features/mail/components/ReadingPane.svelte
- history: 2026-12-09T20:31:55+01:00 reynan via reynan-claude: created
- history: 2026-12-09T20:31:55+01:00 reynan via reynan-claude: approved

## Decision

Profile and fix slow message loading in Mail (IMAP fetch / local cache / UI rendering) so opening a message is snappy.

## Reason

User Windows QA (2026-12-09, batch11, media_1796844689079_04cdca13.jpg): user reported loading a message in Mail is still slow.
