<!-- dossier-format: 1 -->
# FND-114 · Fork change: Quick add (T-719)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-719
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Quick add (T-719)

`frame/src/domain/calendar/quick.ts` (`parseQuick`: English days, dates, times, ranges, lengths and "all day" taken out of the title, the rest from the clicked slot; text it does not understand stays in the title) with `tests/quick.test.ts`; `features/calendar/components/QuickCreate.svelte` (opaque card, title field, what was read, Save and More options); `CalendarPage.svelte` (`slotClicked`, the `quick` state drawn as the placeholder, the card placed beside it inside `.view`, which is now `position: relative`; More options opens the full editor with what was read); `eventWhen` in `lib/format.ts` takes any start/end/allDay; preference `calendar.quick_create` (default on; allow-list in `crates/zephium-core/src/preferences.rs`, frame default, catalog, a switch in Settings > Calendar); 6 `calendar_quick_*` messages; tests `CalendarQuickAdd.component.test.ts`, and the CalendarPage tests that drive the full editor switch it off through a partial `$domain/preferences` mock

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
