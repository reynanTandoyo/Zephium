<!-- dossier-format: 1 -->
# DEC-017 · Skip native messaging for now; drop Google essentials; icon-only mode switch

- kind: decision
- status: approved
- created: 2026-12-01T20:57:52+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-01T20:57:52+01:00 by reynan
- valid-from: 2026-12-01T20:57:52+01:00
- task: T-173
- topic: security,modes
- tags: native-messaging,keepass,essentials,sidebar
- refines: DEC-015
- related: DEC-011, DEC-012
- distinct: FND-007, FND-013, FND-025
- history: 2026-12-01T20:57:52+01:00 reynan via reynan-claude: created
- history: 2026-12-01T20:57:52+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — refines DEC-015
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-011
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-012
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-007
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct FND-013
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-025

## Decision

Skip native messaging on Windows (T-177) and with it the KeePassXC connection and desktop-app unlock for now; remove Gmail and Google Calendar from the Essentials catalog because Mail and Calendar modes cover them; the sidebar mode switch becomes icon-only with larger icons.

## Reason

The user finds native messaging too complicated for now and the Google essentials redundant; icons only reads better with four modes.
