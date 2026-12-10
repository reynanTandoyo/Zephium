<!-- dossier-format: 1 -->
# DEC-064 · Weekly repeat defaults to Mon-Fri; drop the Every weekday preset

- kind: decision
- status: approved
- created: 2026-12-10T08:40:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-10T08:40:38+01:00 by reynan
- valid-from: 2026-12-10T08:40:38+01:00
- task: T-692
- topic: calendar
- supersedes: DEC-060
- code: frame/src/features/calendar/components/RecurrenceFields.svelte, frame/src/domain/calendar/draft.ts
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: created
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: approved

## Decision

Calendar Repeat presets are Never, Daily, Weekly, Monthly, Yearly, Custom (no separate Every weekday preset). Weekly shows the seven M T W T F S S day boxes and starts with Mon-Fri checked and Sat/Sun unchecked; a weekly Mon-Fri rule is shown as Weekly, not as a separate preset. The rest of DEC-060 (Custom interval, weekday pills, nth weekday, last day of month, end condition) stays.

## Reason

reynan (2026-12-10): Every weekday and Weekly are the same layout (seven day boxes), so one Weekly option with Mon-Fri pre-checked is enough.
