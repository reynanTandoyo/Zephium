<!-- dossier-format: 1 -->
# FND-109 · Fork change: Video call for new events (T-729)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-729
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Video call for new events (T-729)

`crates/zephium-calendar`: `CalendarEventDraftV1.online_meeting` (serde default, optional in TypeScript); `google::create` takes a Meet request id and then sends `conferenceDataVersion=1` with `conferenceData.createRequest` (`hangoutsMeet`, `meeting_request`), `graph::create` takes `meeting` and sends `isOnlineMeeting: true` (the calendar's own default provider), both from `oauth_create`; CalDAV creation and every change (`update_event`, `update_occurrence`) answer `unsupported` when it is set; tests in `tests/oauth.rs` and `tests/service.rs`; `online_meeting: None` in `desktop/src/assist_tools/calendar_write.rs`. Preference `calendar.meeting_url` (empty or an `https` address with a host and no credentials, at most 2,000 bytes; `preferences::meeting_room`) in `crates/zephium-core/src/preferences.rs`, frame default and catalog row, `features/settings/components/MeetingRoomRow.svelte` in Settings > Calendar. Frame: `EventEditor.svelte` (`call` per calendar from the account kind in `CalendarPage.svelte`, `room` prop; a new Google or Microsoft event has an Add a Google Meet call / Add a Teams meeting switch, and Add my meeting room appends the room to the notes, where the meeting-link detection reads it); 8 `calendar_call_*`/`calendar_meeting_url_*` messages; test `EventEditorCall.component.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
