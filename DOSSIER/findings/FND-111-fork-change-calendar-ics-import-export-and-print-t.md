<!-- dossier-format: 1 -->
# FND-111 · Fork change: Calendar .ics import, export and print (T-728)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-728
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar .ics import, export and print (T-728)

`crates/zephium-calendar`: `ical::serialize_calendar` (many events, each zone once), `service/import.rs` (`export_calendar`: every cached master of a calendar, read-only ones too, at most 5,000; `import_events`: at most 8 MiB and 500 events, organizer and attendees removed so nothing invites anyone, a UID the calendar already has is skipped, CalDAV PUT with `If-None-Match: *`, Google/Microsoft through `oauth_write_new` (split out of `oauth_create`), a refused event is skipped while a sign-in or server failure stops the import), `CalendarImportV1` in `api.rs`, `MAX_IMPORT_BYTES` re-exported from `service`; test in `tests/service.rs`. `desktop/src/calendar_files.rs` (child module `calendar::files`: `calendar_export_ics` (save dialog, cleaned file name), `calendar_import_ics` (file dialog), `calendar_import_dropped` (only a `.ics` path of the latest native drop, through `mail::dropped_recently`, now `pub(crate)`); UTF-8 only, BOM removed) with the `mod files` lines in `desktop/src/calendar.rs` and three lines in the `desktop/src/lib.rs` command list. Frame: `calendar.importFile`/`importDropped`/`exportFile`, a File section in `CalendarLook.svelte` (Import only for writable calendars), `.ics` files dropped on `CalendarPage.svelte` go to the calendar row they land on (`data-calendar-id` in `CalendarList.svelte`) or the usual calendar, at most 4, outcome in the toolbar status; Print in the toolbar copies the view under its title through `features/calendar/lib/print.ts` and the print styles in `CalendarPage.svelte`; 6 messages; tests in `CalendarPage.component.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
