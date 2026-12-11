<!-- dossier-format: 1 -->
# FND-092 · Fork change: Settings Notifications page (T-229)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-229
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Settings Notifications page (T-229)

`crates/zephium-core/src/preferences.rs` (`notifications.enabled`, `focus.notifications`, `work.notifications`), `frame/src/features/settings/components/sections/NotificationsPage.svelte` (master switch, feature-gated Mail/Calendar/Time/Work sources, Sites list via `sitePermissions` kind notifications), link rows on `MailPage`/`CalendarPage`, `settings-model`/`catalog`/`Settings.svelte`, 12 keys in `frame/messages/*.json`, `NotificationsPage.component.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
