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
- history: 2026-12-14T06:03:52+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Resolved 2026-12-14: not a product bug. The live QA key helper sent keys without scan codes, so KeyboardEvent.code was empty and acceleratorFrom (frame/src/shared/lib/accelerator.ts) named nothing. With scan codes, Ctrl+H, Ctrl+J and Shift+Esc work from the address field, blank sidebar and after the tab menu. One real bug was found and fixed on the way: the address and find inputs swallowed Shift+Esc (0fea8c040).

## Evidence

Live QA 2026-12-14 on Zephium Custom build 1cd0ee7de with real key presses; Settings > Keyboard lists the entries, so the frame keymap is loaded.
