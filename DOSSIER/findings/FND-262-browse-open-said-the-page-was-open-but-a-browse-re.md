<!-- dossier-format: 1 -->
# FND-262 · browse_open said the page was open, but a browse_read 80 ms later was refused as

- kind: finding
- status: approved
- created: 2026-12-24T19:42:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T19:42:22+01:00 by reynan
- valid-from: 2026-12-24T19:42:22+01:00
- task: T-1180
- topic: ai-apps
- history: 2026-12-24T19:42:22+01:00 reynan via reynan-claude: created
- history: 2026-12-24T19:42:22+01:00 reynan via reynan-claude: approved

## Observation

browse_open said the page was open, but a browse_read 80 ms later was refused as unavailable; 1.6 seconds later it worked. After scrolling down, a button that had left the view was missing from the read.

## Evidence

Batch 34 live check, 2026-12-24, installed build 10f50961. Log: mcp: browse tool=browse_read result=unavailable, then ok.
