<!-- dossier-format: 1 -->
# FND-030 · Teams Essential and Calendar Join primitives already exist before T-602

- kind: finding
- status: approved
- created: 2026-12-07T00:20:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-07T00:20:27+01:00 by reynan
- valid-from: 2026-12-07T00:20:27+01:00
- task: T-602
- topic: calendar,modes
- code: crates/zephium-app/src/shell/kept_sites.rs, frame/src/domain/calendar-agenda/meeting.ts, frame/src/domain/calendar-agenda/today.svelte.ts, frame/src/features/calendar/components/EventDetails.svelte, frame/src/features/essentials/components/EssentialTile.svelte, crates/zephium-calendar/src/reminders.rs, desktop/src/focus_alerts.rs
- history: 2026-12-07T00:20:27+01:00 reynan via reynan-claude: created
- history: 2026-12-07T00:20:27+01:00 reynan via reynan-claude: approved

## Observation

Before T-602, the fork already has: (1) teams (https://teams.microsoft.com/) in KEPT_SITES and DEFAULT_ESSENTIALS in kept_sites.rs, inserted unloaded via insert_unloaded_tab; (2) teams.microsoft.com and teams.live.com detection in meeting.ts (missing teams.cloud.microsoft) and a Join button in EventDetails.svelte, but openMeeting calls browserOpenUrl(url, true) and spawns a new tab; (3) AudioControl and CaptureControl (mic/camera badge) on EssentialTile.svelte in Browse mode, while Mail/Calendar/Work hide the Essentials strip; (4) Reminder in zephium-calendar/src/reminders.rs lacks meeting_url and focus_alerts.rs toasts only support body click.

## Evidence

Read crates/zephium-app/src/shell/kept_sites.rs, frame/src/domain/calendar-agenda/meeting.ts, frame/src/domain/calendar-agenda/today.svelte.ts, frame/src/features/calendar/components/EventDetails.svelte, frame/src/features/essentials/components/EssentialTile.svelte, crates/zephium-calendar/src/reminders.rs and desktop/src/focus_alerts.rs.
