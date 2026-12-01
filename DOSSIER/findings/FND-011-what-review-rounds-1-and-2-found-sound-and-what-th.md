<!-- dossier-format: 1 -->
# FND-011 · What review rounds 1 and 2 found sound and what they did not read

- kind: finding
- status: approved
- created: 2026-11-26T23:35:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:26+01:00 by reynan
- valid-from: 2026-11-26T23:35:26+01:00
- task: T-0048
- topic: security,mail,calendar
- tags: review,security,mail,calendar
- distinct: FND-025, FND-007
- related: LES-009, FND-010, FND-012, FND-006
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-025
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related LES-009
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related FND-010
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-007
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-012
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — related FND-006

## Observation

Review round 1 found sound: mail HTML sanitiser, mail_fetch_remote_images (public-address resolver, redirects rechecked), credentials only in the OS vault and zeroized, OAuth PKCE with loopback Host check, CallerPolicy::Main on every new IPC command, pinned migrations, no bindings drift. Round 2 found sound: XML caps, CalDAV hrefs kept on origin, ETag guards, sync-token fallback, store limits. Not read line by line: calendar UI components, recurrence.rs, service/oauth.rs, provider write paths, vtimezone.rs DST cases (now T-082, T-083).

## Evidence

T-0048 notes
