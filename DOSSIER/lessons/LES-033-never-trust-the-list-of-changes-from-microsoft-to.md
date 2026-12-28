<!-- dossier-format: 1 -->
# LES-033 · Never trust the list of changes from Microsoft to be complete: read each incompl

- kind: lesson
- status: approved
- created: 2026-12-28T16:20:26+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: calendar
- approved: 2026-12-28T16:29:46+01:00 by reynan
- valid-from: 2026-12-28T16:29:46+01:00
- history: 2026-12-28T16:20:26+01:00 reynan via reynan-claude: created
- history: 2026-12-28T16:29:46+01:00 reynan via reynan-claude: approved

## Statement

Never trust the list of changes from Microsoft to be complete: read each incomplete entry by its id, and log how many entries could not be read, because silently dropped entries hid real events.

## Valid for

Microsoft Graph calendarView/delta with a personal Microsoft account

## Evidence

FND-359, live checks of cycle 5: window single=0 unreadable=4 from the delta against single=4 from calendarView
