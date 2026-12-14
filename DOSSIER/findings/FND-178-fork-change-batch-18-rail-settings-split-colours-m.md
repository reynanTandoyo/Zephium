<!-- dossier-format: 1 -->
# FND-178 · Fork change: batch 18 (rail, settings split, colours, menus, media, Resources, Ask Zephium)

- kind: finding
- status: approved
- created: 2026-12-14T01:28:36+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-14T01:28:36+01:00 by reynan
- valid-from: 2026-12-14T01:28:36+01:00
- topic: upstream-sync
- history: 2026-12-14T01:28:36+01:00 reynan via reynan-claude: created
- history: 2026-12-14T01:28:36+01:00 reynan via reynan-claude: approved
- history: 2026-12-14T03:54:31+01:00 reynan via reynan-claude: changed — section Observation
- history: 2026-12-14T04:46:40+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Batch 18 (branch fix/batch18, 2026-12-13/14) edits these upstream files beyond the hand-picked upstream commits (T-845..T-879, which are upstream's own changes, picked with -x and listed in DEC-094):
- Rail and profiles (T-822..T-825, T-921..T-923): frame dock ToolShelf.svelte (one-row items, Resources row, DOM shelf menu T-900), Dock.svelte, dock-tools.ts, app/browser/Shell.svelte, domain/profiles avatar.ts and profiles.svelte.ts.
- Settings split and colours (T-841, T-907..T-920): settings-model.ts, catalog.ts, Settings.svelte, mail AccountEditor.svelte; fork-only domain/colours and settings pages.
- Ask Zephium (T-833..T-835, T-886..T-889): assist AssistPanel/Empty/HistoryView/Thread/SiteStyles/StyleBlock, desktop page_assist.rs, work-composition page_assist, engine host page_ops.rs and content_style.js (saved site redesigns), DevTools wake (engine stages).
- Media (T-828, T-880..T-885): core media.rs, app shell media.rs/mini.rs, engine host media.rs, desktop favicon_probe.rs (cover fetch), frame MediaPlayer.svelte and media-player domain.
- Menus (T-890..T-906): core ports/engine.rs float_menus, engine stage.rs (Windows and macOS), desktop lib.rs (chrome_menu_float, tab_menu_run), frame_sources.rs, domain/tabs/tabs.svelte.ts (DOM tab and chrome menu requests), tabs/sidebar/dock/mail/bookmarks/extensions/calendar menus; fork-only shared ContextMenu builders per feature.
- Resources (T-924..T-931): core commands.rs and accelerator.rs (Shift+Esc task_manager_key exception on Windows), ipc lib.rs, app api.rs, engine lib.rs/host mod.rs/windows mod.rs/page_memory.rs and Cargo.toml (Win32_System_Performance), desktop lib.rs and overlay.rs, frame surface/tools/tool-views/architecture.config.js; fork-only engine process_use.rs, windows process_counters.rs and process_owners.rs, desktop resources.rs, frame features/resources.
- Calendar (T-820, T-832): calendar provider google.rs and service oauth.rs (delete without conflict), QuickCreate Esc/Cancel.
- PDF (T-819): global.css imports fork-only styles/tokens/pdf.css.
- QA fixes (2026-12-14): T-933 engine host media.rs (origin guard, one log line per action) and windows automatic_pip.rs/mod.rs (script result); T-934 core media.rs and app shell media.rs (bounded cover retry), fork-only desktop favicon_probe/cover.rs; T-935/T-937 fork-only crates/zephium-cli-models (native.rs, diagnostics.rs, prompt and stream activity), upstream zephium-app diagnostics.rs (sink, 3 lines) and work-composition page_assist/agent.rs (empty event resets idle timer); T-936 core preferences.rs (ui.remembered key) and lib.rs, fork-only core remembered.rs and frame domain/remembered, with the rail, dock, mail and calendar fold stores and Mail ComposePane format moved off localStorage (frame localStorage is per-run, FND-179).
- Retest fixes (2026-12-14): T-934 engine host/media.rs artwork() prefers the YouTube JPEG thumbnail, scripts/test-automatic-pip.mjs test, upstream desktop favicon_probe.rs gains fetch_request (Accept for covers); T-938 upstream desktop/build.rs links /STACK:8388608 on Windows MSVC, test in fork-only desktop/src/resources.rs.

## Evidence

Exact list: git diff --name-status main...fix/batch18 filtered to files that exist in upstream/main (254 paths incl. message catalogs and tests). Worker reports for each lane in the session of 2026-12-13.
