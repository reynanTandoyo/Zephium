<!-- dossier-format: 1 -->
# FND-373 · Fork change: Zephium as Windows default for mail links and calendar files (T-1456, T-1461)

- kind: finding
- status: approved
- created: 2026-12-29T03:48:39+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T03:48:39+01:00 by reynan
- valid-from: 2026-12-29T03:48:39+01:00
- task: T-1461
- topic: upstream-sync
- history: 2026-12-29T03:48:39+01:00 reynan via reynan-claude: created
- history: 2026-12-29T03:48:39+01:00 reynan via reynan-claude: approved

## Observation

Fork-only files: desktop/src/default_browser/windows/query.rs (asks Windows for the current defaults), windows/apps.rs (classes MTO, CAL, ICS), desktop/src/external_outside.rs (queue of outside items, outside_take, event zephium:outside-open), frame/src/features/settings/components/DefaultAppsCard.svelte. Edited upstream files: desktop/src/default_browser.rs (fields mail_default, calendar_default), default_browser/windows.rs, external_links.rs (hand_off calls outside::accept first), desktop/windows/installer-hooks.nsh (removes only classes with this product's own names), GeneralPage.svelte. The private Windows defaults are never written.

## Evidence

git diff 7009fab76..HEAD (cycle of 2026-12-29)
