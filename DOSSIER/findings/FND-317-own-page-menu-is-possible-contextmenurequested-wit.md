<!-- dossier-format: 1 -->
# FND-317 · Own page menu is possible: ContextMenuRequested with Handled and a deferral held

- kind: finding
- status: approved
- created: 2026-12-26T12:12:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T12:12:37+01:00 by reynan
- valid-from: 2026-12-26T12:12:37+01:00
- task: T-1255
- topic: modes
- history: 2026-12-26T12:12:37+01:00 reynan via reynan-claude: created
- history: 2026-12-26T12:12:37+01:00 reynan via reynan-claude: approved

## Observation

Own page menu is possible: ContextMenuRequested with Handled and a deferral held 900 ms, then SetSelectedCommandId runs a WebView2 row (Refresh) and an extension's row inside a submenu; without a choice nothing happens.

## Evidence

test a_held_page_menu_runs_the_row_chosen_later in browser_windows_qualification.rs, passed 2026-12-26 in 5.4 s
