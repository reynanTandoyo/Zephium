<!-- dossier-format: 1 -->
# FND-107 · Fork change: Calendar keyboard shortcuts (T-730)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-730
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar keyboard shortcuts (T-730)

`frame/src/features/calendar/components/CalendarPage.svelte` keys (outside fields): `t` today, `n`/`j`/→ next, `p`/`k`/← previous, `g` go to date, `d` `x` `w` `m` `y` `a` views, `c` new event (was `n`), Backspace/Delete on an open event asks first (scope question for a repeating one, the details panel's own question otherwise, through `EventDetails` bindable `confirming`), `?` toggles the side panel kind `keys` drawn by the new `CalendarKeys.svelte`; 7 `calendar_keys_*` messages; tests in `CalendarPage.component.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
