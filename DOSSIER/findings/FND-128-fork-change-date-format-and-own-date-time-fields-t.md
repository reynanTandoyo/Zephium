<!-- dossier-format: 1 -->
# FND-128 · Fork change: Date format and own date/time fields (T-738)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-738
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: fork-only frame/src/shared/ui/DateField and frame/src/shared/ui/TimeField. Upstream files edited: crates/zephium-core/src/preferences.rs (ui.date-format key, values system|dmy|mdy|ymd, test), desktop/src/assist_tools/settings.rs (ASK_MAY_USE gains ui.date-format; count 32), frame/src/domain/time/clock-format.ts and index.ts (date helpers and field props), frame/src/domain/preferences/preferences.svelte.ts (defaults 24h, dmy, monday), settings catalog and GeneralPage, calendar EventEditor/GoToDate/RecurrenceFields/lib/format.ts, mail compose.ts, text.ts, send-later.ts and date displays, DownloadsList, TaskDetail, mail-invitation checks.ts. 9 new message keys.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
