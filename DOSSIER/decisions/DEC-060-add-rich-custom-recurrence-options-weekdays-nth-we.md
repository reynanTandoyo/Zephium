<!-- dossier-format: 1 -->
# DEC-060 · Add rich custom recurrence options (weekdays, nth weekday, last day of month) without clutter

- kind: decision
- status: superseded
- created: 2026-12-09T21:56:21+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:56:21+01:00 by reynan
- valid-from: 2026-12-09T21:56:21+01:00
- topic: calendar
- code: frame/src/features/calendar/components/RecurrenceFields.svelte, crates/zephium-calendar
- valid-until: 2026-12-10T08:40:38+01:00
- superseded-by: DEC-064
- history: 2026-12-09T21:56:21+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:56:21+01:00 reynan via reynan-claude: approved
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: superseded — by DEC-064

## Decision

Expand Calendar Repeat options with smart presets (Never, Daily, Every weekday, Weekly, Monthly, Yearly, Custom...) and a progressive-disclosure Custom recurrence UI supporting interval, multi-select M-T-W-T-F-S-S weekday pills, monthly by day / last day of month / nth weekday (1st/2nd/3rd/4th/last), and end condition, backed by full RRULE support in zephium-calendar.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849690635_86d9524c.png): Repeat dropdown only has Never/Daily/Weekly/Monthly/Yearly; user requested M/T/W/T/F/S/S combinations, every 1st/2nd/3rd/4th/last weekday of month, last day of month, interval, and clean progressive-disclosure UI.
