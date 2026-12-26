<!-- dossier-format: 1 -->
# FND-318 · Fork change: hand check batch 48 (long screenshots, whole reader article, short

- kind: finding
- status: approved
- created: 2026-12-26T12:36:57+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T12:36:57+01:00 by reynan
- valid-from: 2026-12-26T12:36:57+01:00
- task: T-1254
- topic: upstream-sync
- history: 2026-12-26T12:36:57+01:00 reynan via reynan-claude: created
- history: 2026-12-26T12:36:57+01:00 reynan via reynan-claude: approved

## Observation

Fork change: hand check batch 48 (long screenshots, whole reader article, short sidebar, tick boxes, sign-in row, own page menu)

## Evidence

Fork-only files: engine page_article.rs, own_page_menu.rs, platform/windows/page_article.rs and own_page_menu.rs; desktop own_page_menu.rs; frame features/page-menu, SignInRow.svelte, OtherExtensions.svelte. Upstream files edited: sidebar-mode.svelte.ts (PUT_AWAY is the rail on Windows), native-events.ts, Shell.svelte, Menu.svelte (image on a submenu), core ports/engine.rs (Captured.full), construction.rs (menu handler offers the menu to the frame)
