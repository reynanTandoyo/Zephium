<!-- dossier-format: 1 -->
# DEC-058 · Redesign Calendar EventEditor (New event) panel UI

- kind: decision
- status: approved
- created: 2026-12-09T21:50:44+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:50:44+01:00 by reynan
- valid-from: 2026-12-09T21:50:44+01:00
- topic: calendar
- code: frame/src/features/calendar/components/EventEditor.svelte, frame/src/features/calendar/components/RecurrenceFields.svelte
- history: 2026-12-09T21:50:44+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:50:44+01:00 reynan via reynan-claude: approved

## Decision

Redesign EventEditor into a clean, modern calendar event inspector/editor with a prominent title input, grouped schedule/location/repeat-reminder cards, clean All-day switch alignment, and a sticky Save/Cancel footer.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849409329_adf41db3.png): current EventEditor looks like a raw stacked HTML form with huge dead space at the bottom.
