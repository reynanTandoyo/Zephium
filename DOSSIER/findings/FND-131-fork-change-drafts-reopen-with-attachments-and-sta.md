<!-- dossier-format: 1 -->
# FND-131 · Fork change: Drafts reopen with attachments and stay encrypted (T-743, T-751)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-751
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork changed: desktop/src/mail.rs mail_draft_attachment command (15 MiB cap) registered in lib.rs. crates/zephium-mail/src/engine.rs save_draft encrypts a draft set to encrypt to the sender's own key only (draft_raw) and refuses without one. Frame: domain/mail compose.ts draftCompose, compose.svelte.ts attachStored and protection in saved drafts, mail.svelte.ts isDrafts/resumeDraft (re-enables encryption on an encrypted draft).

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
