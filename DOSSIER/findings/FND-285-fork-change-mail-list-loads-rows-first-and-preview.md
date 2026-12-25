<!-- dossier-format: 1 -->
# FND-285 · Fork change: mail list loads rows first and previews after (T-1206)

- kind: finding
- status: approved
- created: 2026-12-25T22:30:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T22:30:26+01:00 by reynan
- valid-from: 2026-12-25T22:30:26+01:00
- task: T-1206
- topic: upstream-sync
- history: 2026-12-25T22:30:26+01:00 reynan via reynan-claude: created
- history: 2026-12-25T22:30:26+01:00 reynan via reynan-claude: approved

## Observation

Fork-only file crates/zephium-mail/src/row_memory.rs remembers, in memory only, the rows read in this session, so a reload fetches only flags for them. Edits in engine.rs, imap.rs, lib.rs and desktop/src/mail.rs (first page without previews, previews ten at a time, new log fields). On an upstream merge keep the two-step load.
