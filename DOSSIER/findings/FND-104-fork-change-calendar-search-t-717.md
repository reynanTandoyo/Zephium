<!-- dossier-format: 1 -->
# FND-104 · Fork change: Calendar search (T-717)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-717
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar search (T-717)

`crates/zephium-calendar/src/service.rs` `CalendarService::search` (visible calendars, title/notes/place/organizer/attendees, case-insensitive, each event at its next occurrence or latest past one, a year back and two ahead, at most `MAX_SEARCH_RESULTS` 50, query at most 200 characters) and its test in `tests/service.rs`; `desktop/src/calendar.rs` `calendar_search` (the query is never logged) and its line in the `desktop/src/lib.rs` command list; frame `calendar.search` in `domain/calendar/calendar.svelte.ts`, the new `features/calendar/components/EventSearch.svelte` in the CalendarPage toolbar (results float under the field, choosing one goes through `eventOpen.request`), 4 `calendar_search*` messages, CalendarPage tests

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
