<!-- dossier-format: 1 -->
# FND-101 · Fork change: Undo send and Send later (T-706)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-706
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Undo send and Send later (T-706)

`crates/zephium-store/src/mail_scheduled_v10.sql` (`FORK_META` v10: `mail_scheduled`, the whole draft sealed, account cascade) and `mail_cache/scheduled.rs` (`schedule`, `scheduled`, `scheduled_due`, `scheduled_failed`, `reschedule`, `unschedule`; at most 50, 80 MiB sealed), pinned fingerprint and the version asserts in `fork_migrations.rs` moved to 10; `crates/zephium-mail/src/cache_seal.rs` `ScheduledKeyVault` (own vault entry `app.zephium.mail-scheduled\|key`, so Clear stored mail keeps scheduled messages readable); `desktop/src/mail_scheduled.rs` (child module `mail::scheduled`: `mail_schedule_send`, `mail_scheduled`, `mail_scheduled_draft`, `mail_reschedule`, `mail_cancel_scheduled`, `MailScheduledV1`, a sending task started from `mail::install` that sends what is due while `mail.enabled`, retries after 1 to 16 minutes and stops after 5 failures; change kind `Scheduled`); preference `mail.undo_send` (0/5/10/20/30 s, default 5) in `crates/zephium-core/src/preferences.rs`, frame defaults and catalog, row in Settings > Mail; frame `ComposeSession` states `waiting` and `scheduled` (`send({ undoSeconds })`, `undoSend`, `sendNow`, `schedule`; closing during the wait sends at once), `ComposePane` (Undo / Send now strip, Send later menu with `features/mail/lib/send-later.ts` times and a date-time field), `MailStore.scheduled`/`openScheduled`/`editScheduled`/`sendScheduledNow`/`cancelScheduled`, `ScheduledList.svelte` and the Scheduled entry in `FolderTree.svelte`; tests `SendLater`, `send-later`, compose unit tests. Messages go out only while the app runs

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
