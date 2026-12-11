<!-- dossier-format: 1 -->
# FND-102 · Fork change: Snooze (T-711)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-711
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Snooze (T-711)

`crates/zephium-mail/src/snooze.rs` (`Snoozed` entries keyed by account and Message-ID, at most 300 and 60 KiB, `due`, retry back-off), `imap.rs` `uids_by_message_id`, `engine.rs` `snoozed_folder` (finds or creates a top-level `Snoozed` folder) and `unsnooze` (clears `\Seen`, moves back to INBOX), engine flow test; `desktop/src/mail_snooze.rs` (child module `mail::snooze`: app setting `mail.snoozed`, `mail_snooze`, `mail_snoozed`, `mail_unsnooze`, a 30 s task started from `mail::install` that brings due messages back while `mail.enabled`, forgets a message that is gone and backs off after failures); frame `MailStore.snoozed`/`snooze`/`unsnooze`/`snoozedUntil`, the Snooze menu after Archive in `MailPage.svelte` (Later today, Tomorrow, Next Monday, a picked time through `FolderPrompt`'s `fieldType="datetime-local"`), the "Snoozed until" banner in `ReadingPane.svelte`, `laterChoices(now, "today")` in `features/mail/lib/send-later.ts`; 9 `mail_snooze*` messages; tests `Snooze`, `send-later`. Messages come back only while the app runs

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
