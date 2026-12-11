<!-- dossier-format: 1 -->
# FND-085 · Fork change: Interface fonts and sizes (T-222)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-222
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Interface fonts and sizes (T-222)

`frame/src/domain/appearance/fonts.ts` (font and size lists, retired id mapping, lazy `loadFont` per face), `frame/src/styles/fonts/*.css` and `files/*.woff2` (8 OFL subsets: Latin, Latin Extended, Cyrillic), `assets/fonts/` (NOTICE and OFL texts, listed in `desktop/tauri.conf.json` resources and in `scripts/release/third_party_notices.py`), `frame/src/shared/testing/scale-audit.ts` and the `*Scale*.component.test.ts` / `fonts` / `FontPicker` tests. Edits to upstream files: `crates/zephium-core/src/preferences.rs` (`INTERFACE_FONTS`, `INTERFACE_SIZES` 12 to 18, `rounded`/`serif`/`mono` migrate to `nunito`/`source-serif`/`jetbrains-mono`), `frame/src/styles/axes/type.css`, `domain/appearance/theme.ts` and `index.ts`, `FontPicker.svelte`, `AppearancePage.svelte`, `ThemeGallery.svelte`, `shared/ui/Button/control.css`, Mail `MessageList.svelte` (row height follows the size), Calendar `TimeGrid.svelte`, `look_*` keys in `frame/messages/*.json`, `frame/bundle-budgets.json`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
