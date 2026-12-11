<!-- dossier-format: 1 -->
# FND-113 · Fork change: Out of office and focus time events (T-721)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-721
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Out of office and focus time events (T-721)

`crates/zephium-calendar`: `EventKind` (`default`, `out_of_office`, `focus_time`) on `model::Event`; iCalendar reads `X-ZEPHIUM-EVENT-TYPE` (`OUT-OF-OFFICE`/`FOCUS-TIME`) or Outlook's `X-MICROSOFT-CDO-BUSYSTATUS:OOF` and writes both (`ical::event_kind`, `kind_lines`; `ical/patch.rs` replaces only those two when the kind changes); Google reads `eventType` and `google::kind_fields` sends `eventType` with `outOfOfficeProperties`/`focusTimeProperties` (`autoDeclineMode: declineNone`) only on creation, a later change of type is `unsupported`; Microsoft maps `showAs: oof` both ways (`busy` when it stops being away), focus time is `unsupported` there; `kind` optional on `CalendarEventDraftV1` (absent keeps the event's kind) and `CalendarOccurrenceV1` (absent for an ordinary event); tests in `tests/patch.rs` and `tests/oauth.rs`; `kind` in the struct literals of `desktop/src/assist_tools/calendar_{read,write}.rs`. Frame: `EventKind`/`eventKindOf` and `EventForm.kind` in `domain/calendar/draft.ts`, `kindText`/`titleWithKind` in `features/calendar/lib/format.ts`, a Show as select in `EventEditor.svelte` (no Focus time on Microsoft, locked while editing a Google event), stripes for away and an inner line for focus with `data-kind` in `TimeGrid.svelte`/`MonthGrid.svelte`, the kind named in `AgendaList.svelte` and `EventDetails.svelte`; 6 `calendar_kind_*`/`calendar_field_kind` messages; tests `EventKinds.component.test.ts`, `draft.test.ts`. Working days and hours were already in place (`calendar.work_*`)

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
