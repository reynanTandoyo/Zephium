<!-- dossier-format: 1 -->
# FND-176 · Live QA 2026-12-13 (agent, installed build f45c27fb3): a Google invitation for a

- kind: finding
- status: approved
- created: 2026-12-13T21:17:34+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T21:17:34+01:00 by reynan
- valid-from: 2026-12-13T21:17:34+01:00
- task: T-749
- topic: calendar
- history: 2026-12-13T21:17:34+01:00 reynan via reynan-claude: created
- history: 2026-12-13T21:17:34+01:00 reynan via reynan-claude: approved
- history: 2026-12-13T21:39:28+01:00 reynan via reynan-claude: changed — section Cause

## Observation

Live QA 2026-12-13 (agent, installed build f45c27fb3): a Google invitation for an event on reynanhenry@gmail.com's secondary 'Appointments' calendar, sent to tandoyo@bub-agema.de (Microsoft 365 mailbox), is still shown 'Not verified' and cannot be answered. The DKIM path runs (log: mail: command=invitation_dkim ok=false, twice) but the google.com signature check fails on the message as read back over IMAP. The reason was not logged; the next build logs a closed reason code and signature counts.

## Cause

The log of the next build said reason=no_part with signatures=2 google=true gmail=true: the DKIM check looked the calendar part up by the frame's part number, which is the IMAP BODYSTRUCTURE number (1-based over attachments and text/calendar parts), while mime::attachment_bytes numbers mail_parser's attachments (Google's inline text/calendar alternative is not one). The signature itself survives Microsoft 365: a probe on the invitation saved as .eml verified d=google.com and d=gmail.com, and both calendar parts parse as Google group-calendar invitations vouched for the company address. Fixed in e50fae856 (compare every signed calendar part).
