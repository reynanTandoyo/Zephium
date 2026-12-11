<!-- dossier-format: 1 -->
# FND-069 · Fork change: Calendar reminders (T-0044)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-0044
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar reminders (T-0044)

`crates/zephium-calendar/src/reminders.rs` (pure plan: times from `DISPLAY`/`AUDIO` alarms and the default reminder, declined events skipped, missed batching, `Ledger` of fired keys saved as JSON in the app setting `calendar.reminder-ledger`), `CalendarService::reminders` in `service.rs`, tests in `tests/reminders.rs`; `desktop/src/calendar.rs` (`spawn_reminders` scheduler, re-planned by a bump of `REPLAN` in `changed()`, sleeps at most 60 s, stopped on shutdown) and `focus_alerts::calendar_reminder` (toast with the title and start time only). Settings `calendar.reminders` and `calendar.default_reminder`: allow-list in `preferences.rs`, defaults and catalog rows in frame, `calendar_*` strings in `frame/messages/*.json`. Edits to upstream files: `pub mod reminders` and `pub use jiff` in `crates/zephium-calendar/src/lib.rs`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
