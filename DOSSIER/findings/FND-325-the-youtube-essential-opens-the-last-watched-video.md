<!-- dossier-format: 1 -->
# FND-325 · The YouTube Essential opens the last watched video instead of the home page: an

- kind: finding
- status: approved
- created: 2026-12-26T17:40:42+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T17:40:42+01:00 by reynan
- valid-from: 2026-12-26T17:40:42+01:00
- task: T-1266
- topic: modes
- history: 2026-12-26T17:40:42+01:00 reynan via reynan-claude: created
- history: 2026-12-26T17:40:42+01:00 reynan via reynan-claude: approved

## Observation

The YouTube Essential opens the last watched video instead of the home page: an Essential stores only the address of the page last open in it, and closing it (kept_slot in crates/zephium-app/src/shell/tabs.rs) puts it back with that address. There is no separate start page.

## Evidence

reynan, hand check 2026-12-26; code read of tabs.rs and kept_sites.rs at fba2b2f85
