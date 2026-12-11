<!-- dossier-format: 1 -->
# FND-070 · Fork change: Toast clicks (T-058)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-058
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Toast clicks (T-058)

Windows only: `ToastNotification.Activated` in `desktop/src/focus_alerts.rs` (bounded `Retained` map of live toasts, `CoIncrementMTAUsage`, `OnClick` actions; `windows` feature `Foundation` in `desktop/Cargo.toml`); a click brings the window forward, a mail toast then emits `zephium:mail-show-inbox` and runs `mode.mail` (`mail::show_inbox_from_toast`), a reminder puts its `CalendarOpenRequestV1` in a 60 s slot, emits `zephium:calendar-open-requested` and runs `mode.calendar` (`calendar::open_from_toast`, command `calendar_take_open_request`); `Reminder` gains `calendar_id`/`uid`/`at` in `zephium-calendar`; frame: two names in `native-events.ts`, `eventOpen.request` in `calendar-link`, listeners in the Calendar store and `MailStore`. Edits to upstream files: `notify` gains an `on_click` argument (`work_alerts.rs` passes `None`), `lib.rs` command/event lists and `focus_alerts::install`. macOS ignores the click action.

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
