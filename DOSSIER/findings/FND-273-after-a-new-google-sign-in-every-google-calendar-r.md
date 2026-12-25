<!-- dossier-format: 1 -->
# FND-273 · After a new Google sign-in every Google calendar refreshes and AI access can wri

- kind: finding
- status: approved
- created: 2026-12-25T14:10:56+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T14:10:56+01:00 by reynan
- valid-from: 2026-12-25T14:10:56+01:00
- task: T-1179
- topic: ai-apps
- history: 2026-12-25T14:10:56+01:00 reynan via reynan-claude: created
- history: 2026-12-25T14:10:56+01:00 reynan via reynan-claude: approved

## Observation

After a new Google sign-in every Google calendar refreshes and AI access can write to them again; the earlier refusals came from the expired sign-in

## Evidence

Live check 2026-12-25 on the installed build 74a3819ce, 18 of 18 passed: 11 calendars refreshed with 0 errors, 0 accounts need a sign-in, 8 calendars writable and 0 sign-in needed; create, move, delete and Undo of an event on one Google calendar confirmed after a refresh (the other writable calendars were not written to); a Gmail message to itself arrived once and was moved to Trash.
