<!-- dossier-format: 1 -->
# FND-073 · Fork change: Password managers in setup (T-175)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-175
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Password managers in setup (T-175)

`frame/src/domain/extensions/password-managers.ts` (the shared list of 11 managers, ids, store links), onboarding `lib/passwords.svelte.ts` (the choice), `components/steps/Passwords.svelte`, `marks/passwords/` (copied icons), `onb_passwords_*` keys in `frame/messages/*.json`, the Kee entry in `frame/src/features/webext/lib/catalog.ts` (`icons/kee.png`, `webext_catalog_kee`). Edits to upstream files: `lib/flow.ts` (step `passwords` after `essentials`), `lib/camera.ts` (`SHOTS.passwords`), `components/Onboarding.svelte` (step, heading, scene layout, bar label, store page opened after `onfinish()` through `browserOpenUrl`), `frame/src/app/onboarding/tests/OnboardingApp.component.test.ts`, `frame/src/features/onboarding/tests/flow.test.ts`; the onboarding JS budget in `frame/bundle-budgets.json` was raised for the icons and step

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
