<!-- dossier-format: 1 -->
# FND-061 · Fork change: Calendar cache (T-0041, T-0040)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0041
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar cache (T-0041, T-0040)

`crates/zephium-store/src/calendar_cache.rs`, `calendar_schema_v1.sql` (`FORK_META` v2), `calendar_oauth_v31.sql` (`FORK_META` v3: kind `oauth` with provider/client id/tenant columns, tables rebuilt with rows kept), `calendar_indexes_v32.sql` (`FORK_META` v4: restores `idx_calendar_events_range`/`_uid`), `hub/calendar.rs`, `actor/calendar.rs`. Tables `calendar_accounts`, `calendars`, `calendar_events` sit in the app-wide `fork.sqlite` database (`FORK_META` v1–v4, not `META` v29–v32), never hold a password; raw iCalendar text is capped at 8 MiB per resource

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
