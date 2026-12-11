<!-- dossier-format: 1 -->
# FND-130 · Fork change: Calendar provider diagnostics and Google invitation answers (T-748)

- kind: finding
- status: approved
- created: 2026-12-11T10:08:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:08:26+01:00 by reynan
- valid-from: 2026-12-11T10:08:26+01:00
- task: T-748
- topic: upstream-sync
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:08:26+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: fork-only crates/zephium-calendar/src/diagnostics.rs (sink set in desktop/src/calendar.rs install). google.rs: checked() logs op, status and Google reason and maps 400 to invalid_input; GoogleCopy and find_copy_by_ical_uid. service/oauth.rs: a copy the account organizes (or one organized in another writable calendar of the account) is answered by the reply mail only; otherwise answer as the attendee marked self. desktop/src/calendar.rs logs every invitation_respond outcome. Frame: calendarFailureText in features/mail/lib/text.ts, InvitationCard shows the cause.

## Evidence

Commits on fix/batch15; current file list from git diff --name-status upstream/main...HEAD.
