<!-- dossier-format: 1 -->
# FND-197 · Outlook holiday calendar 'Feiertage in Deutschland' shows '(No title)' events be

- kind: finding
- status: approved
- created: 2026-12-15T22:08:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T22:08:16+01:00 by reynan
- valid-from: 2026-12-15T22:08:16+01:00
- topic: calendar
- history: 2026-12-15T22:08:16+01:00 reynan via reynan-claude: created
- history: 2026-12-15T22:08:16+01:00 reynan via reynan-claude: approved

## Observation

Outlook holiday calendar 'Feiertage in Deutschland' shows '(No title)' events beside real holidays: the sync stores exception copies of the yearly series (RECURRENCE-ID in UTC, empty SUMMARY) and the calendar renders them as separate untitled timed events (00:00Z shown as 01:00 to 01:00) instead of merging them into the series; read-only, so they cannot be deleted.
