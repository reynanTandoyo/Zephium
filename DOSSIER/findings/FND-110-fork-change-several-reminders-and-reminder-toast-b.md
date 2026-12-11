<!-- dossier-format: 1 -->
# FND-110 · Fork change: Several reminders and reminder toast buttons (T-725, T-726)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-725
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Several reminders and reminder toast buttons (T-725, T-726)

`desktop/src/focus_alerts.rs`: `notify_with_actions` (up to 5 buttons, the first reporting `action`, later ones `action1`..`action4`; `action_index`, `pick_click` over a slice, so an unknown argument runs nothing), `ToastSnooze` (a `selection` input `snoozeTime` and a quiet Snooze button reporting `snooze`; `snooze_minutes` takes only an offered choice, read from `ToastActivatedEventArgs.UserInput`, which needs the `Foundation_Collections` feature added to the `windows` line in `desktop/Cargo.toml`), `calendar_reminder` gains Open and Snooze; `desktop/src/calendar.rs` (`SNOOZE_CHOICES` 5/15/60 minutes, `SNOOZED` in memory, at most 32, `snooze_reminder`/`take_snoozed`/`next_snoozed`, shown again by the reminder pass, dropped while reminders are off; Join stays the T-607 button). Frame: `EventEditor.svelte` lists further reminders with a remove button and Add reminder (at most 5, none on Microsoft calendars, a time from elsewhere kept as its own choice); 6 `calendar_toast_open`/`calendar_snooze*`/`calendar_reminder_add`/`_remove` messages; test `EventEditorReminders.component.test.ts`. macOS shows no buttons

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
