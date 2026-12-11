<!-- dossier-format: 1 -->
# FND-106 · Fork change: Duplicate an event, move it to another calendar (T-723)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-723
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Duplicate an event, move it to another calendar (T-723)

`frame/src/domain/calendar/draft.ts` `canMoveCalendar` (only a plain event of one's own: not read-only, not repeating, no organizer or attendees); `EventDetails.svelte` Duplicate (also for read-only events, while a writable calendar exists) opens a new-event editor with the event's fields in its own calendar or the usual one; `EventEditor.svelte` `movable` shows the calendar choice when editing; `CalendarPage.svelte` `duplicate` and the move in `save` (the copy is written first, the original removed after, a failed copy leaves it untouched); message `calendar_duplicate`; tests in `CalendarPage.component.test.ts` and `draft.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
