<!-- dossier-format: 1 -->
# FND-103 · Fork change: Mail to event and task (T-713)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-713
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Mail to event and task (T-713)

`frame/src/domain/calendar-link/new-event.svelte.ts` (`newEvent`: a pending new-event request with title and notes, bounded, opens Calendar) and its export in `calendar-link/index.ts`; `CalendarPage.svelte` opens the editor on the next hour today with them once a calendar can take it (nothing is saved until the person saves); Mail's message menu (`features/mail/lib/menus.ts` `calendar`/`tasks` context) has Create event… (while Calendar is on) and Add as task (Tasks inbox through `taskSession(profile, "mail")`), handled in `MailPage.svelte`; 5 `mail_menu_create_*`/`mail_event_from`/`mail_task_*` messages; tests `MailToEventTask`, `menus`, `CalendarPage`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
