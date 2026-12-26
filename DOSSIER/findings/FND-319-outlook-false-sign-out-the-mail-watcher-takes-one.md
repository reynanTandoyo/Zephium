<!-- dossier-format: 1 -->
# FND-319 · Outlook false sign-out: the mail watcher takes one refused login as a failed sig

- kind: finding
- status: approved
- created: 2026-12-26T14:36:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T14:36:53+01:00 by reynan
- valid-from: 2026-12-26T14:36:53+01:00
- task: T-1259
- topic: mail
- history: 2026-12-26T14:36:53+01:00 reynan via reynan-claude: created
- history: 2026-12-26T14:36:53+01:00 reynan via reynan-claude: approved

## Observation

Outlook false sign-out: the mail watcher takes one refused login as a failed sign-in, marks the account and stops; reads still work and one sync clears the mark.

## Evidence

diagnostics log 2026-12-26 11:56:53 watch failed kind=authentication failed; sign_in_again ok at 11:12; mail_sync ok and failed=false at 14:36
