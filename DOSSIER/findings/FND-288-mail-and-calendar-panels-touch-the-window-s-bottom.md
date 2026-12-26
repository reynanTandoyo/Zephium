<!-- dossier-format: 1 -->
# FND-288 · Mail and Calendar panels touch the window's bottom edge, because the shell drops

- kind: finding
- status: approved
- created: 2026-12-26T02:55:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T02:55:19+01:00 by reynan
- valid-from: 2026-12-26T02:55:19+01:00
- task: T-1233
- topic: mail
- history: 2026-12-26T02:55:19+01:00 reynan via reynan-claude: created
- history: 2026-12-26T02:55:19+01:00 reynan via reynan-claude: approved

## Observation

Mail and Calendar panels touch the window's bottom edge, because the shell drops its bottom padding in the modes

## Evidence

Live check of batch 42; Shell.svelte class:pb-0={inMode}
