<!-- dossier-format: 1 -->
# FND-083 · Fork change: Rail, stable store button, password manager open and pin, click latency (T-213, T-212, T-211, T-210)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-213
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Rail, stable store button, password manager open and pin, click latency (T-213, T-212, T-211, T-210)

`SidebarHeader.svelte` (Windows launcher cell is a spacer) and `Shell.svelte` (the compact mode switch always sits in the rail column above search; idle prefetch of Settings, Mail and Calendar; `mode-body-in` 200ms); `AddressField.svelte` and `StoreInstallRail.svelte` (reserved slot for Add/Remove from Zephium); `frame/src/domain/webext/webext.svelte.ts` (`confirm()` pins a listed password manager once after install), `PasswordManagerGroup.svelte` (pin switch; the Open button was removed because it froze the app, see the T-228 row); `browser.css` (`stage-in` and `settings-view-in` 200ms), `EssentialTile`, `EssentialsRail`, `ModeWord`, `PrivateReturn`, `SpaceBar`, `TabRail` (press spring `--motion-base`). Tests `RailBesidePanel`, `StoreButtonStable`, `PasswordManagerGroup`, `review.svelte.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
