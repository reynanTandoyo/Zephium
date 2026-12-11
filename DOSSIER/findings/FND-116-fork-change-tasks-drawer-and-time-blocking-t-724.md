<!-- dossier-format: 1 -->
# FND-116 · Fork change: Tasks drawer and time blocking (T-724)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-724
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Tasks drawer and time blocking (T-724)

`frame/src/domain/resources/tasks.svelte.ts` `TaskSession.timeBlock` (one `replace` write: due date, time, length and the link to the event); `frame/src/domain/calendar/task.ts` (`blockMinutes` 15 to 480, default 60; `timeBlockOf`; `TASK_DRAG` and the bounded `readDraggedTask`); new `features/calendar/components/TaskDrawer.svelte` (lazy side-panel kind `tasks`: open tasks of the `calendar` task session, rows dragged under `TASK_DRAG` and a Schedule button for keyboards (next full hour today, else 09:00 on the day shown); it writes the event in the usual calendar and, once the event is listed, links the task to it, and hands the grid its `drop` through a bindable prop while it shows, so CalendarPage carries none of it); `TimeGrid.svelte` `ontaskdrop` (a dashed line where the block starts, only while the drawer is open); `CalendarPage.svelte` (Tasks toolbar button, `dropTask`); `EventEditor.svelte` loads `GuestsField` lazily (CalendarPage chunk budget); 6 `calendar_tasks*` messages; tests `CalendarTimeBlock.component.test.ts`, `time-block.test.ts`, `task-session.svelte.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
