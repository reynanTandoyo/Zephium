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
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:25+01:00 reynan via reynan-claude: approved

## Observation

Nothing in Mail, Calendar or OAuth has been checked against a real server or account: all tests use fakes (fake IMAP server, fake CalDAV, fake providers), real Microsoft/Google sign-in, real SMTP/STARTTLS, native toasts, the mail reading pane in native WebView2 and drag-to-folder were never observed. These are T-051 (person with the company account) and T-052.

## Evidence

Done-task notes T-0020..T-0045 ("fakes only", "not run in the native app")
