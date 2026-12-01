<!-- dossier-format: 1 -->
# FND-006 · Mail, Calendar and OAuth are verified with fakes only, never live

- kind: finding
- status: approved
- created: 2026-11-26T23:35:25+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:25+01:00 by reynan
- valid-from: 2026-11-26T23:35:25+01:00
- task: T-051
- topic: testing,mail,calendar,oauth
- tags: tests,fakes,live-accounts
- related: FND-012, FND-007, FND-011
- distinct: DEC-007, FND-022, DEC-004, DEC-005, DEC-006, FND-014, FND-015
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-012
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-007
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-022
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-007
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — related FND-011
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-004
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-005
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-006
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-014
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-015

## Observation

Nothing in Mail, Calendar or OAuth has been checked against a real server or account: all tests use fakes (fake IMAP server, fake CalDAV, fake providers), real Microsoft/Google sign-in, real SMTP/STARTTLS, native toasts, the mail reading pane in native WebView2 and drag-to-folder were never observed. These are T-051 (person with the company account) and T-052.

## Evidence

Done-task notes T-0020..T-0045 ("fakes only", "not run in the native app")
