<!-- dossier-format: 1 -->
# DEC-004 · Mail is IMAP and SMTP only: no Exchange, POP3 or default-mail-app registration

- kind: decision
- status: approved
- created: 2026-11-26T23:34:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:13+01:00 by reynan
- valid-from: 2026-11-26T23:34:13+01:00
- task: T-0019
- standing: yes
- topic: mail
- code: crates/zephium-mail
- tags: imap,smtp,exchange,pop3
- distinct: FND-025, FND-006, DEC-012
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-025
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-006
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-012

## Decision

Mail supports IMAP and SMTP only (plus OAuth for Gmail and Microsoft 365). No Exchange (EWS or Graph mail), no POP3, and Zephium is not registered as the Windows default mail app.

## Reason

The company mail server is IMAP (checked in Thunderbird, T-0019); mailto links inside Zephium already open Mail.

## Rejected

Exchange support (T-0035); POP3 and Windows default mail app (T-071).
