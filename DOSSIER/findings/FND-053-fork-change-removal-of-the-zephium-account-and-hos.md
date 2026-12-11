<!-- dossier-format: 1 -->
# FND-053 · Fork change: Removal of the Zephium account and hosted "Zephium AI" (T-0007)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0007
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Removal of the Zephium account and hosted "Zephium AI" (T-0007)

deleted `crates/zephium-account`, `desktop/src/account*`, frame `domain/account`, `features/account`, settings account pages; Cloud provider code removed across agentic/app/work-composition/desktop/frame. Upstream changes to these files will conflict: keep them deleted. `DialogHost.svelte`, `SettingsDialog.component.test.ts` (renamed from `AccountDialog`) and `dialog-cancel.test.ts` retargeted to `SettingsDialog.svelte`; account mock removed from `SettingsSearchScroll.component.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
