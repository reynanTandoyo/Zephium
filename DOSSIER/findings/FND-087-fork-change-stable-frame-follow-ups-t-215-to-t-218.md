<!-- dossier-format: 1 -->
# FND-087 · Fork change: Stable frame follow-ups (T-215 to T-218, T-226, DEC-022)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-215
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Stable frame follow-ups (T-215 to T-218, T-226, DEC-022)

`frame/src/styles/browser.css` (`stage-fade`, `sidebar-sheet-in` and `sidebar-panel-in` fade only), `frame/src/app/browser/Shell.svelte` (zero-height `.notice-layer` over the tab list for `SidebarPagePermission`, `HidingBar` and the split prompt; idle prefetch of Settings, Mail and Calendar restored), `frame/src/features/address/components/AddressField.svelte` and `PageRequestCard.svelte` (`.request-layer`), `frame/src/features/sidebar/components/UtilityTray.svelte` (`[data-align]` out-ranks Disclosure's `[data-align="end"]`), `frame/src/features/tabs/components/TabRow.svelte` (`--label-reserve` mask instead of label margin), `docs/fork-ui-rules.md` ("Notices over the list", "Deliberate layout animation"); tests `NoticeLayer`, `StableMotion` (with `notice-state.svelte.ts`) and the hover test in `TabRow.component.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
