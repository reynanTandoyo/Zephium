<!-- dossier-format: 1 -->
# DEC-008 · Mail is blocked while a private window is in front (option A)

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- task: T-104
- topic: mail,security
- code: desktop/src/mail.rs
- tags: private-window,mail,privacy
- related: FND-012
- distinct: FND-007
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-012
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-007

## Decision

While a private window is in front, every Mail command refuses; mailto links there use the normal open-in-another-app card; background notifications keep running.

## Reason

Private browsing shares the one main window; without a check, cached mail stays readable and mailto opens compose with the person accounts.

## Rejected

B: a separate mail cache for private windows; C: no change.
