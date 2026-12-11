<!-- dossier-format: 1 -->
# FND-108 · Fork change: Calendar's own name and colour (T-727)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-727
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar's own name and colour (T-727)

`desktop/src/calendar_display.rs` (child module `calendar::display`: app setting `calendar.display`, a map calendar id to `{name, color}`, at most 200 entries, names at most 100 characters without control characters, colours `#RRGGBB` only; `calendar_set_display(calendar, name, color)` (null or empty goes back to the calendar's own; entries of removed calendars dropped); applied to `calendar_calendars`, `calendar_events` and `calendar_search` answers, so a sync never undoes it and no store migration is needed) with the `mod display` lines in `desktop/src/calendar.rs` and the command line in `desktop/src/lib.rs`; frame `calendar.setDisplay`, a paint-brush button on each row of `CalendarList.svelte` (shown on hover or focus, its place always kept) opening side-panel kind `look` drawn by the new `CalendarLook.svelte` (name field, ColorWell, Save once, Use original); 8 `calendar_look_*` messages; tests in `CalendarPage.component.test.ts` and the display unit tests

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
