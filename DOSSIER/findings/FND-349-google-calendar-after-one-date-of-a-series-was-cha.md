<!-- dossier-format: 1 -->
# FND-349 · Google Calendar: after one date of a series was changed, changing the whole series fails until the next sync

- kind: finding
- status: approved
- created: 2026-12-28T10:44:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T10:44:55+01:00 by reynan
- valid-from: 2026-12-28T10:44:55+01:00
- task: T-1432
- topic: calendar
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: created
- history: 2026-12-28T10:44:55+01:00 reynan via reynan-claude: approved

## Observation

Google Calendar: after one date of a series was changed, changing the whole series fails until the next sync. Changing or deleting one date gives the series a new version on Google's side; Zephium keeps the old version mark and sends it with the next change of the whole series.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28: one date, then all dates, twice: refused each time; after a sync it worked
