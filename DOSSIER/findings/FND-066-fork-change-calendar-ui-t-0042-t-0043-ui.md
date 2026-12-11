<!-- dossier-format: 1 -->
# FND-066 · Fork change: Calendar UI (T-0042, T-0043 UI)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0042
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar UI (T-0042, T-0043 UI)

new `frame/src/domain/calendar/` (store over the `calendar_*` IPC, date and layout math, event drafts, meeting links) and `frame/src/features/calendar/` (day, week, month, agenda, editor, accounts); `calendarChanged` added to `frame/src/shared/ipc/native-events.ts`; `calendar_*` messages in `frame/messages/*.json`; recorded size for the lazy `CalendarPage.svelte` in `frame/bundle-budgets.json`. Repeating events are edited, moved and deleted per scope (`This event` uses `calendar_update_occurrence`/`calendar_delete_occurrence`, `All events` the series with its own start and structured recurrence)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
