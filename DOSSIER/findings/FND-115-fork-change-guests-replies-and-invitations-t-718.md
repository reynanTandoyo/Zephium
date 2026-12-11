<!-- dossier-format: 1 -->
# FND-115 · Fork change: Guests, replies and invitations (T-718)

- kind: finding
- status: approved
- created: 2026-12-11T08:10:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T08:10:48+01:00 by reynan
- valid-from: 2026-12-11T08:10:48+01:00
- task: T-718
- topic: upstream-sync
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: created
- history: 2026-12-11T08:10:48+01:00 reynan via reynan-claude: approved

## Observation

What the fork owns or changed: Guests, replies and invitations (T-718)

`crates/zephium-calendar`: `CalendarEventDraftV1.attendees` (optional; absent keeps the guests; at most `MAX_DRAFT_GUESTS` 100, each checked by `api::guest_address_ok`, lower-cased and once), `apply_draft` keeps a known guest's reply and adds a new one as needs-action, `api::guests_changed`; CalDAV (`service.rs` `organize`): an event with guests gets the account's own address as ORGANIZER, a guest change on another organizer's event is `forbidden`, and the server sends the invitations when it schedules (RFC 6638), nothing is mailed by Zephium; Google sends `attendees` (with the replies it has) and `sendUpdates=all` (`google::guest_fields`); Microsoft sends `attendees` (type required) and Exchange invites; guest changes on a single occurrence are `unsupported`; tests in `tests/service.rs` and `tests/oauth.rs`; `attendees: None` in `desktop/src/assist_tools/calendar_write.rs`. Frame: `EventForm.guests`/`guestsEdited` in `domain/calendar/draft.ts`, `rsvpText`/`isGuestAddress` in `features/calendar/lib/format.ts`, new `features/calendar/components/GuestsField.svelte` in `EventEditor.svelte` (shown while `CalendarPage.svelte` `guestsAllowed`: a new event, or one without an organizer or organized from the calendar's account; not for a single occurrence), each reply in `EventDetails.svelte`; 9 `calendar_guest*`/`calendar_rsvp_*` messages; tests `EventGuests.component.test.ts`, `draft.test.ts`

## Evidence

Moved from the fork-owned files table in CLAUDE.md section 4 (2026-12-11). The current file list comes from `git diff --name-status upstream/main...HEAD`.
