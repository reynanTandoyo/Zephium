<!-- dossier-format: 1 -->
# FND-140 · Fork change: DKIM check for Google secondary-calendar invitations (T-749, DEC-078)

- kind: finding
- status: approved
- created: 2026-12-12T02:09:00+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T02:09:00+01:00 by reynan
- valid-from: 2026-12-12T02:09:00+01:00
- task: T-749
- topic: upstream-sync
- history: 2026-12-12T02:09:00+01:00 reynan via reynan-claude: created
- history: 2026-12-12T02:09:00+01:00 reynan via reynan-claude: approved
- history: 2026-12-13T21:39:28+01:00 reynan via reynan-claude: changed — section Observation

## Observation

Fork-only crates/zephium-mail/src/dkim.rs (ring verification, Failure::code, signers() for closed diagnostics), mime::calendar_parts (every calendar part of a raw message, no part numbers), and desktop/src/mail_dkim.rs (DnsQuery_UTF8 TXT lookup on Windows, dig on macOS; compares every signed calendar part with the shown invitation; one diagnostics line per refusal reason). Edits: CalendarInvitationV1.sender_verified, calendar_invitation_parse takes the message (desktop/src/calendar.rs, crates/zephium-calendar invite files, frame mail-invitation store). Upstream edits: desktop/Cargo.toml adds the windows feature Win32_NetworkManagement_Dns; desktop/src/lib.rs registers the module.

## Evidence

Commits on fix/batch16 (2026-12-11/12); current file list from git diff --name-status upstream/main...HEAD.
