<!-- dossier-format: 1 -->
# DEC-080 · Sleeping tabs on Windows are frozen like Edge, shown dimmed, not unloaded

- kind: decision
- status: approved
- created: 2026-12-11T23:14:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T23:14:59+01:00 by reynan
- valid-from: 2026-12-11T23:14:59+01:00
- task: T-772
- topic: modes
- history: 2026-12-11T23:14:59+01:00 reynan via reynan-claude: created
- history: 2026-12-11T23:14:59+01:00 reynan via reynan-claude: approved

## Decision

On Windows a sleeping tab is frozen like Edge's sleeping tabs (WebView2 suspend): it keeps its Back/Forward history and scroll position, and the tab list shows it dimmed as asleep. Zephium does not fully unload tabs that have history, scroll or a page opener.

## Reason

WebView2 cannot restore history, scroll position or the popup link after an unload; freezing keeps them and still saves memory.

## Rejected

Freeze then unload after a longer time (loses Back/Forward); always unload fully (loses history and popup links).
