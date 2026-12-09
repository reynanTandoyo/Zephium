<!-- dossier-format: 1 -->
# DEC-052 · Add Back/Close button to Downloads and utility side panels

- kind: decision
- status: superseded
- created: 2026-12-09T21:43:57+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:43:57+01:00 by reynan
- valid-from: 2026-12-09T21:43:57+01:00
- topic: modes
- code: frame/src/app/browser/Shell.svelte, frame/src/features/downloads/components/DownloadsPanel.svelte
- valid-until: 2026-12-09T21:46:09+01:00
- superseded-by: DEC-053
- history: 2026-12-09T21:43:57+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:43:57+01:00 reynan via reynan-claude: approved
- history: 2026-12-09T21:46:09+01:00 reynan via reynan-claude: superseded — by DEC-053

## Decision

Add a Back or Close button to the header of Downloads (and sibling utility panels opened from the Profile menu or rail) so users can return to the browser tabs sidebar in one click.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849005430_45b29323.jpg): opening Profile -> Downloads opens the Downloads utility panel with no Back or Close button in its header, leaving no obvious way to return to the browser tabs sidebar.
