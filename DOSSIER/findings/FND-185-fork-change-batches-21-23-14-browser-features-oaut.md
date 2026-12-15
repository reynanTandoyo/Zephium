<!-- dossier-format: 1 -->
# FND-185 · Fork change: batches 21-23 (14 browser features, OAuth scope, split view, Resources)

- kind: finding
- status: approved
- created: 2026-12-14T23:26:30+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T23:26:30+01:00 by reynan
- valid-from: 2026-12-14T23:26:30+01:00
- topic: upstream-sync
- history: 2026-12-14T23:26:30+01:00 reynan via reynan-claude: created
- history: 2026-12-14T23:26:30+01:00 reynan via reynan-claude: approved
- history: 2026-12-15T01:35:24+01:00 reynan via reynan-claude: changed — section Observation
- history: 2026-12-15T02:13:44+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Batches 21-23 (branch fix/batch21, 2026-12-14) add 14 browser features and the batch 21 fixes. Upstream commits picked with -x in the same branch are upstream's own and listed in DEC-094.
- OAuth (T-962, FND-183): zephium-oauth flow.rs sends `scope` on the Microsoft code redemption; error.rs/token.rs/lib.rs and desktop oauth.rs log provider_error codes.
- Split view (T-940): app shell operations.rs, browser_pages.rs, view_lifecycle.rs (browser page in front defers the split); log `split: outcome=`.
- Mail/Tasks (T-941, T-942, T-945): MailPage.svelte, MessageList.svelte (thread fold), ReadingPane.svelte, tasks Tasks/TasksPage/page-view, tools previews TasksView.
- Resources (T-943, T-944): desktop resources.rs + platform/windows.rs (chrome WebView2 MemoryUsageTargetLevel Low when hidden), domain/mail store-cache.ts releaseBodies, features/resources.
- QR (T-952): fork-only shared/lib/qr (Nayuki qrcodegen port, MIT), address PageQrDialog/qr-request; command page.qr.
- Privacy (T-955, T-956): fork-only core tracking.rs, clear_on_quit.rs, app shell/clear_on_quit.rs, settings ClearOnQuit.svelte; engine windows stage.rs NavigationStarting rewrite; preferences.rs.
- Archived tabs and reading list (T-954, T-953): FORK_META v14 archived_tabs_v14.sql (+FTS), v15 reading_list_v15.sql in store fork_migrations.rs; fork-only core archive.rs/reading_list.rs, ipc archive.rs/reading_list.rs, store actor+hub files, app shell archive_ipc.rs/reading_list.rs, desktop archive_commands.rs/reading_list_commands.rs, frame domain/reading-list, features/reading-list, history ArchivedTabs.svelte, tools ReadingListView.
- Boost (T-960), Reader (T-947), Translate (T-959), Screenshot (T-951): fork-only desktop boost.rs, reader.rs, page_translate.rs, screenshot.rs; engine page_translate.rs + page_translate_js/*, screenshot.rs + windows/screenshot.rs (CDP capture); work-composition page_assist/translate.rs; frame features reader/translate/screenshot, address SiteBoost.svelte, session reader.svelte.ts, translate.svelte.ts, translate-languages.ts, styles/tokens/reader.css (imported in global.css). Commands page.reader, page.translate, page.screenshot(.visible/.region/.full; Ctrl+Shift+X).
- Tab groups (T-949): fork-only core items/groups.rs, app shell/groups.rs, desktop tab_groups.rs, frame domain/tabs/groups.ts, tabs GroupRow/GroupMenu/group-hue.css/group-menu.ts; edits TabList.svelte, TabMenu.svelte, tab-menu.ts, items.rs. Colour/fold in ui.remembered key zephium.tabgroups.v1 (no migration).
- User scripts, gestures, link hints (T-950, T-958): fork-only core gestures.rs, userscripts/program.rs, engine host userscripts_windows.rs, link_hints.rs/.js, windows gesture_input.rs, desktop userscripts.rs, frame features/userscripts; edits userscripts metadata.rs/mod.rs, scriptlets_windows.rs, middle_click.rs. Link hints Ctrl+Shift+E on Windows.
- Glance and web panels (T-948, T-957): fork-only engine overlay_plan.rs, host/page_open/glance_menu.rs ("Open in Glance" context item), windows glance_scrim.rs; app shell glance.rs, web_panels.rs, overlay_layout.rs; frame domain/glance, domain/web-panels, features glance/web-panels, session/web-panel.svelte.ts; edits window_layout.rs, engine stage.rs, layout.svelte.ts.
- Shared upstream files touched by several features: desktop/src/lib.rs (mods, page.* allow-list, chrome menu items), core commands.rs, app lib.rs/api.rs/projections.rs/shell mod.rs, ipc lib.rs, engine lib.rs/host mod.rs, frame Shell.svelte, AddressField.svelte, chrome-menu.ts, ChromeMenu.svelte, ToolShelf.svelte, dock-tools.ts, settings catalog/pages, architecture.config.js, bundle-budgets.json.
- Startup budget: TranslateBar, ScreenshotOverlay, GlanceBar and the tab-group menu (LazyContextMenu) load on demand so the browser stays at 23 startup requests; browser startup JS budget raised 606375 -> 635616 bytes for the always-visible tab groups, address-bar buttons, menu items and messages.
- Merge notes: TabMenu.svelte and tab-menu.ts carry both the side-panel/reading-list entries and the group entries; frame/messages/*.json conflicts keep both key sets.
- Batch 21-23 QA fixes (2026-12-15): Reader cover (core item.rs TabState.reader + page_covered, items.rs set_reader_cover, app api.rs/shell mod.rs Command::ReaderCover, shell pdf_documents.rs reader_cover, desktop reader.rs page_reader_cover + lib.rs registration); screenshot holds the chrome modal (frame domain/surface chrome-modal.ts chromeModalSettled + index.ts export, Shell.svelte requestScreenshot); overlay pages revealed (engine windows stage.rs placement_may_reveal + overlay diagnostics, windows pdf_documents.rs note shared); Glance Escape (engine overlay_plan.rs is_glance_page, windows mod.rs GLANCE_ESCAPE accelerator, engine lib.rs export, desktop lib.rs ShortcutPressed branch, app api.rs/shell mod.rs/glance.rs Command::GlanceEscape); link hints Ctrl+Shift+A on Windows (core commands.rs); six native_* menu labels in all 13 frame/messages locales.
- Reader fix (2026-12-15, d2e1a4ad3): desktop reader.rs reads at engine committed_epoch and sends the cover as a plain command; upstream edits: engine host/page_reader.rs (refused() note per refusal reason), desktop page_assist.rs (one reader: switch line), engine lib.rs erasure test expects capture Rejected on Windows.
