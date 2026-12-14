<!-- dossier-format: 1 -->
# FND-181 · App shortcuts do not fire while the browser chrome has focus on Windows

- kind: finding
- status: approved
- created: 2026-12-14T05:21:09+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T05:21:09+01:00 by reynan
- valid-from: 2026-12-14T05:21:09+01:00
- task: T-939
- topic: modes
- code: frame/src/app/browser/BrowserApp.svelte
- history: 2026-12-14T05:21:09+01:00 reynan via reynan-claude: created
- history: 2026-12-14T05:21:09+01:00 reynan via reynan-claude: approved

## Observation

On Windows, app shortcuts (Ctrl+H, Ctrl+J, Shift+Esc) open History/Downloads/Resources when the page has focus, but do nothing while the browser chrome has focus (sidebar address field, blank sidebar, a sidebar tab button, the Settings page).

## Evidence

Live QA 2026-12-14 on Zephium Custom build 1cd0ee7de with real key presses; Settings > Keyboard lists the entries, so the frame keymap is loaded.
