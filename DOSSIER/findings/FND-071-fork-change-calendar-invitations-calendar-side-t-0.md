<!-- dossier-format: 1 -->
# FND-071 · Fork change: Calendar invitations, calendar side (T-0045 part 1)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:47+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:47+01:00 by reynan
- valid-from: 2026-12-11T08:10:47+01:00
- task: T-0045
- topic: upstream-sync
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:47+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Calendar invitations, calendar side (T-0045 part 1)

`crates/zephium-calendar/src/invite.rs` (pure iTIP: `parse` of a bounded REQUEST/CANCEL/REPLY/COUNTER into `Invitation`, own-address matching, SEQUENCE+DTSTAMP `compare`, `build_reply` for a `METHOD:REPLY` with only the user's ATTENDEE, `event_to_store`, `plan_cancel`, `apply_reply`), `parse_itip` in `ical.rs` (METHOD, ROLE, RSVP, DTSTAMP), `service/invite.rs` (`find_by_uid`, `describe_invitation`, `respond_invitation`, `apply_cancel`, `apply_reply`; answers are written to CalDAV under the organizer UID; on Google they import the event under its iCalUID or set the own response on the stored copy (`attendeesOmitted`, `sendUpdates=none`); on Microsoft they answer the stored copy (`accept`/`tentativelyAccept`/`decline`, `sendResponse: false`) or create a copy without attendees; instance-only answers need a stored series on Google and are `unsupported` on Microsoft; cancel and reply stay CalDAV only; a stored copy from another organizer is `forbidden`, an outdated message `conflict`), tests in `tests/invite.rs`; `desktop/src/calendar.rs` (`calendar_invitation_parse`/`_respond`/`_apply_cancel`/`_apply_reply`, bounded table of the last 64 parsed invitations keyed by an opaque id; settings `calendar.invitation_decline=keep` and `calendar.invitation_cancel=mark` are in the `preferences.rs` allow-list; unset keeps the event, only `remove` deletes). `calendar_invitation_parse` also takes the message From addresses: `Invitation::sender_matches` (From = ORGANIZER for request/cancel, = the replying attendee for reply) is computed in Rust and stored with the invitation, and `_respond`/`_apply_cancel`/`_apply_reply` answer `forbidden` when it failed; the frame check in `frame/src/domain/mail-invitation/` is display only. The REPLY is returned for the mail side to send, never sent here. Edits to upstream files: the four commands in the list in `desktop/src/lib.rs`, `pub(crate)` on helpers in `ical.rs`/`api.rs`, `pub(super)` on test helpers in `tests/service.rs`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
