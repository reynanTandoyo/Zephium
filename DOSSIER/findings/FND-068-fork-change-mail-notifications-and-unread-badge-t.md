<!-- dossier-format: 1 -->
# FND-068 · Fork change: Mail notifications and unread badge (T-0033)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-0033
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail notifications and unread badge (T-0033)

`frame/src/domain/mail/unread.svelte.ts` (unread total, alert batching, `mailUnread`; the only new file in `domain/mail`, plus one export line in its `index.ts`), `frame/src/features/sidebar/` (count on the Mail segment and the rail mark), `desktop/src/focus_alerts.rs` (`mail_notify_new` command and its toast text). Small edits in `desktop/src/lib.rs` (command list), `crates/zephium-core/src/preferences.rs` (`mail.notifications` allow-list), `frame/src/domain/preferences/preferences.svelte.ts` and `frame/src/features/settings/lib/catalog.ts` (the switch). Toasts carry a count only, never a sender, subject or body. Mark all read (T-710, DEC-066): `mail_notify_new` takes the batch `count`; `desktop/src/mail.rs` keeps the announced Inbox UID ranges (`Arrival`, at most 64, `take_arrivals`, `batch_uids` at most 1000 UIDs) and the toast's one quiet button (`ToastAction.quiet`: no bring-forward) marks exactly that batch read after a UIDVALIDITY check; label `mail_toast_mark_read` through `menu_text`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
