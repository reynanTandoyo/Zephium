<!-- dossier-format: 1 -->
# FND-086 · Fork change: Mail remote-image policy, default account, Calendar time zone (T-224, T-225)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-224
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail remote-image policy, default account, Calendar time zone (T-224, T-225)

App settings `mail.remote_images` (never\|ask\|always, default ask), `mail.default_account` (account id, empty = first) and `calendar.time_zone` (IANA id, empty = machine zone): allow-list entries and shape checks in `crates/zephium-core/src/preferences.rs`, defaults in `frame/src/domain/preferences/preferences.svelte.ts`, catalog rows in `frame/src/features/settings/lib/catalog.ts` with the bounded zone list `frame/src/shared/lib/time-zones.ts` (moved from settings `lib/` by T-722). `ReadingPane.svelte` fetches through `mail_fetch_remote_images` on open when "always" (once per message, never in a private window) and hides Load images on "never"; `MailStore.defaultAccount()` picks From for new messages; `MailSettings.svelte` holds the default-account select. `crates/zephium-calendar/src/tz.rs` (`set_preferred`, `viewer_zone`, `parse_preferred`) replaces `TimeZone::system()` in `model.rs` floating times and `reminders.rs`; `desktop/src/calendar.rs` `apply_time_zone()` reads the setting per command, sync and reminder pass. Unknown or empty zone keeps the machine zone. 12 message keys in `frame/messages/*.json`; tests `MailCalendarChoices.component.test.ts` and the `tz`/`preferences` unit tests. No store migration.

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
