<!-- dossier-format: 1 -->
# DEC-054 · Remove extra top gap above mode icons in compact browser rail

- kind: decision
- status: approved
- created: 2026-12-09T21:47:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:47:51+01:00 by reynan
- valid-from: 2026-12-09T21:47:51+01:00
- topic: modes
- code: frame/src/app/browser/Shell.svelte, frame/src/features/tabs/components/Sidebar.svelte
- history: 2026-12-09T21:47:51+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:47:51+01:00 reynan via reynan-claude: approved

## Decision

Align the top inset of the compact left rail in Browse mode (including beside AI/utility panels) with Mail mode so there is no blank vertical gap above the 4 mode icons.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849207289_4743aadb.jpg vs media_1796849225588_47e7df35.png): when a panel/tool is open beside the compact rail in Browse mode, an empty top gap appears above the 4 mode icons unlike in Mail mode.
