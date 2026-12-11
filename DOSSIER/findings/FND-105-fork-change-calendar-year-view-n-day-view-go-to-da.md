<!-- dossier-format: 1 -->
# FND-105 · Fork change: Calendar Year view, N-day view, go to date (T-720)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-720
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar Year view, N-day view, go to date (T-720)

`frame/src/domain/calendar-agenda/dates.ts` (`CalendarView` gains `days` and `year`, `customDayCount` 2 to 14 with default 4, `visibleDays`/`rangeOf`/`stepAnchor` take the span; a year step keeps the date, 29 February becomes the 28th) and the same type in `domain/calendar/calendar.svelte.ts`; new `features/calendar/components/YearGrid.svelte` (twelve small months, a dot on days with events, a day opens the Day view, a month name opens the month) and `GoToDate.svelte` (toolbar button, floating date card, key `g`); `CalendarPage.svelte` (view options, keys `x` and `y`), `MiniMonth.svelte` (`count`), `lib/format.ts` (year title); preference `calendar.custom_days` (allow-list in `crates/zephium-core/src/preferences.rs`, frame default, catalog row, Settings > Calendar select); 8 messages; tests in `dates.test.ts` and `CalendarPage.component.test.ts` (the Day radio locators are exact now that "4 days" exists)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
