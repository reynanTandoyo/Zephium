<!-- dossier-format: 1 -->
# ASM-002 · The company mail server accepts IMAP and SMTP sign-in with a password, so OAuth

- kind: assumption
- status: approved
- created: 2026-11-26T23:35:29+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:29+01:00 by reynan
- valid-from: 2026-11-26T23:35:29+01:00
- state: confirmed
- task: T-085
- topic: mail,oauth
- confirmed: 2026-11-27T06:43:01+01:00 by reynan
- tags: imap,smtp,password,company-mail
- related: DEC-005
- history: 2026-11-26T23:35:29+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:29+01:00 reynan via reynan-claude: approved
- history: 2026-11-27T06:43:01+01:00 reynan via reynan-claude: confirmed — reynan: the company mail account is set up with email address, password and server (IMAP), no Microsoft or Google sign-in
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-005

## Assumption

The company mail server accepts IMAP and SMTP sign-in with a password, so OAuth is not needed for the company account.

## Reason

T-0019 confirmed IMAP; password sign-in was not tried against the real server yet.

## Affects

T-051, T-085

## Confirmation

reynan: the company mail account is set up with email address, password and server (IMAP), no Microsoft or Google sign-in
