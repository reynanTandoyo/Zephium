<!-- dossier-format: 1 -->
# FND-112 · Fork change: Second time zone and a time zone per event (T-722)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-722
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Second time zone and a time zone per event (T-722)

preference `calendar.secondary_time_zone` (same IANA shape check as `calendar.time_zone` in `crates/zephium-core/src/preferences.rs`, frame default, catalog row and a select in Settings > Calendar); `frame/src/domain/time/clock-format.ts` `formatZoneHour`/`zoneShortName`; `TimeGrid.svelte` `secondZone` (a second hour column, gutter 104px, zone names in the head); `EventForm.wallZone` and `inLocalTime` in `frame/src/domain/calendar/draft.ts` (a picked zone writes the times as typed with that `tzid`); a Time zone select in `EventEditor.svelte` for timed events; 5 messages; tests `CalendarTimeZones.component.test.ts`, `clock-format.test.ts`, `draft.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
