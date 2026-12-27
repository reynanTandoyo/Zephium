<!-- dossier-format: 1 -->
# FND-339 · Fork change: Essentials keep a start page and an own name (T-1265)

- kind: finding
- status: approved
- created: 2026-12-27T21:21:12+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-27T21:21:12+01:00 by reynan
- valid-from: 2026-12-27T21:21:12+01:00
- task: T-1265
- topic: upstream-sync
- history: 2026-12-27T21:21:12+01:00 reynan via reynan-claude: created
- history: 2026-12-27T21:21:12+01:00 reynan via reynan-claude: approved

## Observation

Fork change: Essentials keep a fixed start page and an own name (T-1265). Data: app setting fork.essential_pages (not in the saved session), crates/zephium-app/src/shell/essential_pages.rs with its tests (fork-only). Closing, startup (bootstrap.rs), duplicate checks and background running (kept_sites.rs) use the start page. Commands EditEssential and AddEssential (api.rs, actor/mod.rs, shell/operations.rs), desktop/src/essentials.rs (fork-only). Frame: domain/tabs/essentials.svelte.ts, features/essentials/components/EssentialEdit.svelte, features/settings/components/EssentialsList.svelte (fork-only); small edits in Shell.svelte, TabMenu.svelte, tab-menu.ts, EssentialTile.svelte, TabsPage.svelte, catalog.ts, search-words.ts. Upstream file crates/zephium-core/src/items.rs got set_unloaded_url. Merge note: kept_slot and restore_kept_slot in tabs.rs must keep the start page, not the last address.

## Evidence

commits dac38baab to bb2b19d89
