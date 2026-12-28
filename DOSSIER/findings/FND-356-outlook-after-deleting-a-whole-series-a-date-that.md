<!-- dossier-format: 1 -->
# FND-356 · Outlook: after deleting a whole series, a date that was moved before stays visible

- kind: finding
- status: approved
- created: 2026-12-28T13:02:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T13:02:13+01:00 by reynan
- valid-from: 2026-12-28T13:02:13+01:00
- task: T-1438
- topic: calendar
- history: 2026-12-28T13:02:13+01:00 reynan via reynan-claude: created
- history: 2026-12-28T13:02:13+01:00 reynan via reynan-claude: approved

## Observation

A date of an Outlook series that was moved is stored as an event of its own (the change comes without the original start, see convert() in provider/graph.rs), so deleting the series leaves it in Zephium. Syncs in the next 32 seconds did not remove it; deleting it by hand worked.

## Evidence

Live test in Zephium Custom 1.0.5, 2026-12-28, own test series in April 2027 (removed)
