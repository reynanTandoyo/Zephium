<!-- dossier-format: 1 -->
# FND-122 · The Calendar Print button (T-728) does nothing in the installed batch14 app; the cause is not checked yet

- kind: finding
- status: approved
- created: 2026-12-11T08:47:06+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:47:06+01:00 by reynan
- valid-from: 2026-12-11T08:47:06+01:00
- task: T-739
- topic: calendar
- history: 2026-12-11T08:47:06+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:47:06+01:00 reynan via reynan-claude: approved
- history: 2026-12-11T08:48:56+01:00 reynan via reynan-claude: changed — title
- history: 2026-12-11T08:48:56+01:00 reynan via reynan-claude: changed — section Observation

## Observation

reynan, 2026-12-11, installed batch14: pressing the Calendar Print button does nothing. The button calls window.print() from the app frame (calendar/lib/print.ts); why no print dialog opens in WebView2 is not checked yet (T-740).
