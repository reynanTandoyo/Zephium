<!-- dossier-format: 1 -->
# FND-081 · Fork change: Settings navigation, Mail and Calendar settings (T-220, T-223, DEC-023)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-220
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Settings navigation, Mail and Calendar settings (T-220, T-223, DEC-023)

`frame/src/features/settings/lib/settings-model.ts` (groups Features, Browser, AI, Work, Mail, Calendar, Tools, App; `featureSections` gates each group on its feature switch; `effectiveSection` falls back to Features), `lib/catalog.ts`, `lib/settings-state.svelte.ts`, `components/Settings.svelte`, `components/SettingsNavigation.svelte`, `components/sections/{MailPage,CalendarPage}.svelte`, `frame/src/features/mail/components/MailSettingsPage.svelte` and `frame/src/features/calendar/components/CalendarSettingsPage.svelte` (lazy, reuse `MailSettings`, `RuleEditor`, `AccountsPanel`; `embedded` props), `loadMailSettings`/`loadCalendarSettings` in the two `index.ts`, a settings-to-mail/calendar entry in `frame/architecture.config.js`, recorded lazy sizes in `frame/bundle-budgets.json`, 6 `section_*`/`calendar_settings_*` keys in `frame/messages/*.json`. Search follows the same gating

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
