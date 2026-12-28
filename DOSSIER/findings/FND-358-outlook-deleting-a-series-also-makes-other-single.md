<!-- dossier-format: 1 -->
# FND-358 · Outlook: deleting a series also makes other single events of that calendar vanis

- kind: finding
- status: approved
- created: 2026-12-28T15:25:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T15:25:59+01:00 by reynan
- valid-from: 2026-12-28T15:25:59+01:00
- task: T-1438
- topic: calendar
- history: 2026-12-28T15:25:59+01:00 reynan via reynan-claude: created
- history: 2026-12-28T15:25:59+01:00 reynan via reynan-claude: approved

## Observation

Outlook: deleting a series also makes other single events of that calendar vanish from Zephium: a single event made 25 s earlier was gone right after the series was deleted and stayed gone after three syncs; the other calendars kept theirs. The full read that T-1438 added does not bring it back; whether Microsoft leaves it out or Zephium drops it is not known yet.
