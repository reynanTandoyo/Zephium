<!-- dossier-format: 1 -->
# FND-089 · Fork change: Pinned extension spot and password manager group (T-228)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-228
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Pinned extension spot and password manager group (T-228)

`frame/src/features/dock/components/Dock.svelte` (`pins` snippet, `.dock-pins`: one row in the wide dock, a column in the rail, over the kept sites, hidden when empty), `frame/src/features/extensions/components/PinnedExtensions.svelte` (`compact` prop, no fade), `frame/src/app/browser/Shell.svelte` (passes `PinnedExtensions` to both docks, removed from the tab list), `frame/src/domain/webext/webext.svelte.ts` (flag `zephium.webext.password-managers-pinned` pins installed password managers once), `PasswordManagerGroup.svelte` (rows "Use <name>" and "Show its button in the sidebar", no Open), `settings_passwords_*` and `onb_passwords_where` keys, tests `DockPins`, `PinSwitch`, `PasswordManagerGroup`, `review.svelte.test.ts`, `docs/fork-password-managers.md`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
