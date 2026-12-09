<!-- dossier-format: 1 -->
# DEC-061 · Highlight Sundays and statutory non-working public holidays in red

- kind: decision
- status: approved
- created: 2026-12-09T21:59:02+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:59:02+01:00 by reynan
- valid-from: 2026-12-09T21:59:02+01:00
- topic: calendar
- code: frame/src/features/calendar/components/MiniMonth.svelte, frame/src/features/calendar/components/MonthGrid.svelte, frame/src/features/calendar/components/TimeGrid.svelte, desktop/src/calendar.rs
- history: 2026-12-09T21:59:02+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:59:02+01:00 reynan via reynan-claude: approved

## Decision

Style Sundays in red across MiniMonth, MonthGrid, and TimeGrid, and fetch/cache official statutory (non-working) public holidays for the user's region/timezone (excluding observances like Rosenmontag or Mother's Day) to mark those dates in red with holiday title tooltips.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849867484_1a28162e.png): requested making Sundays red in Calendar and marking official non-working public holidays (ignoring observances like Rosenmontag or Mother's Day) in red based on the user's timezone/region.
