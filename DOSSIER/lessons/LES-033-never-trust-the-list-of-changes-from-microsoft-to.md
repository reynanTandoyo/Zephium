<!-- dossier-format: 1 -->
# LES-033 · Never trust the list of changes from Microsoft to be complete: read each incompl

- kind: lesson
- status: draft
- created: 2026-12-28T16:20:26+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: calendar
- history: 2026-12-28T16:20:26+01:00 reynan via reynan-claude: created

## Statement

Never trust the list of changes from Microsoft to be complete: read each incomplete entry by its id, and log how many entries could not be read, because silently dropped entries hid real events.

## Valid for

Microsoft Graph calendarView/delta with a personal Microsoft account

## Evidence

FND-359, live checks of cycle 5: window single=0 unreadable=4 from the delta against single=4 from calendarView
