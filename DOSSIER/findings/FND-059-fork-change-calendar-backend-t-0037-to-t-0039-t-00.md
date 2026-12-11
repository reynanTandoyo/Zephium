<!-- dossier-format: 1 -->
# FND-059 · Fork change: Calendar backend (T-0037 to T-0039, T-0040 backend, T-0041, T-0043 backend)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:46+01:00 by reynan
- valid-from: 2026-12-11T08:10:46+01:00
- task: T-0037
- topic: upstream-sync
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:46+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar backend (T-0037 to T-0039, T-0040 backend, T-0041, T-0043 backend)

new `crates/zephium-calendar` (iCalendar parsing and writing with a VTIMEZONE per used zone in `vtimezone.rs`, RRULE expansion, CalDAV with sync-token or ETag deltas, ICS subscriptions, single-occurrence edit/delete via RECURRENCE-ID override and EXDATE, in-memory event cache backed by the durable `EventCache` in `persist.rs`; passwords in the vault as `app.zephium.calendar\|<account id>`; Google Calendar API v3 (`syncToken`) and Microsoft Graph (`calendarView/delta`, expanded instances; Microsoft occurrences are cached with the series id as UID and the original start as RECURRENCE-ID, This event changes the instance and All events only the series title, notes, place and reminder) accounts in `provider/` and `service/oauth.rs`, bearer tokens from `zephium-oauth` `TokenSessions` (`Purpose::Calendar`), refresh tokens only in the OS vault under the oauth entry; OAuth accounts are kind `oauth` with provider, client id and tenant columns, META v31 `calendar_oauth_v31.sql`) and `desktop/src/calendar.rs` (`calendar_*` IPC incl. `calendar_update_occurrence`/`calendar_delete_occurrence` and `calendar_add_oauth_account(grant, name)`, event `zephium:calendar-changed`, 5-minute due check with 15-minute staleness, stopped on shutdown; the app setting `calendar.enabled` (explicit `false`/`0`/`off` disables) stops sync and the reminder scheduler and makes every `calendar_*` command answer `unsupported`, switching it on restarts them within seconds; `http::send` refuses a redirect from a public host to a private, loopback or link-local one via `is_private_host`, while a private server the person typed stays allowed; a hop from a public host to another site is sent with `HttpRequest::public_only` through a second client without proxy whose resolver keeps only public addresses (`http::PublicOnlyResolver`, same rules as the mail image fetcher); edits, moves, occurrence changes and invitation answers write back by patching the stored resource text (`ical/patch.rs`, `serialize_event_over`: only changed modelled properties are replaced, every other line, component and VTIMEZONE passes through; Google and Microsoft write partial PATCH bodies, so their other fields stay), floating and unknown-`TZID` times are the machine's local wall-clock time (`tz.rs` maps Windows names and `UTC+hh:mm`), VTIMEZONEs cover the years in use up to the present (`vtimezone::component_span`), and CalDAV discovery may follow a calendar home to a sibling host of the same registrable domain). Accounts, calendars, sync state and events live in the store (see Calendar cache); an old `calendar.json` is imported once and renamed to `calendar.json.migrated`. Edits to upstream files only: `mod calendar`, the command and event lists and `calendar::install` in `desktop/src/lib.rs`, dependency lines in `desktop/Cargo.toml`, workspace entries in root `Cargo.toml`/`Cargo.lock`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
