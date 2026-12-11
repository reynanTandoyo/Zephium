<!-- dossier-format: 1 -->
# FND-100 · Fork change: Opaque floating surfaces (T-694, DEC-065)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-694
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Opaque floating surfaces (T-694, DEC-065)

edits to upstream files: `frame/src/styles/tokens.css` and `styles/axes/palette.css` (`--color-menu` is `var(--color-float)`), `frame/src/shared/ui/Menu/surface.css` (`.ui-menu` solid, no blur), `features/search/components/{EngineMenu,TabSwitcher}.svelte`, `features/dock/components/ToolShelf.svelte`, `features/tabs/components/RailSpaces.svelte`, `features/work/components/board/EntityCard.svelte`; tests `shared/ui/Menu/tests/FloatingSurfaces.component.test.ts` (inventory of floating surfaces, light and dark) and the updated `MenuMaterial` test. A new floating surface with text belongs in that inventory

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
