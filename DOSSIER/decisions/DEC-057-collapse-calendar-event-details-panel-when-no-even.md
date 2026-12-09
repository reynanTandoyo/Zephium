<!-- dossier-format: 1 -->
# DEC-057 · Collapse Calendar event details panel when no event is selected or edited

- kind: decision
- status: approved
- created: 2026-12-09T21:50:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:50:11+01:00 by reynan
- valid-from: 2026-12-09T21:50:11+01:00
- topic: calendar
- code: frame/src/features/calendar/components/CalendarPage.svelte, frame/src/features/calendar/components/EventDetails.svelte
- history: 2026-12-09T21:50:11+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:50:11+01:00 reynan via reynan-claude: approved

## Decision

Hide the right-hand Calendar event details/editor pane when no event is selected and the user is not creating/editing an event, and provide a Close button to collapse it back to full-width calendar view.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849370904_1e6043b1.jpg): the right-hand EventDetails panel ('Choose an event to see its details here.') stays permanently open and wastes horizontal calendar grid space.
