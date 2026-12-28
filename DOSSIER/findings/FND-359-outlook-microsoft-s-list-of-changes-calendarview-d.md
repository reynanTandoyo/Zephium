<!-- dossier-format: 1 -->
# FND-359 · Outlook: Microsoft's list of changes (calendarView/delta) names single events, m

- kind: finding
- status: approved
- created: 2026-12-28T15:45:31+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T15:45:31+01:00 by reynan
- valid-from: 2026-12-28T15:45:31+01:00
- task: T-1438
- topic: calendar
- history: 2026-12-28T15:45:31+01:00 reynan via reynan-claude: created
- history: 2026-12-28T15:45:31+01:00 reynan via reynan-claude: approved

## Observation

Outlook: Microsoft's list of changes (calendarView/delta) names single events, moved dates and series only by id, without start or title, for this personal account. Zephium could not read such an entry and dropped it, so a single event made or changed outside Zephium did not arrive until a full read, and a full read made from the delta lost all single events. The plain calendarView lists them in full. Measured in the log of cycle 5: window single=0 unreadable=4 (delta) against single=4 (plain).
