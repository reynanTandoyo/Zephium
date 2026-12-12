<!-- dossier-format: 1 -->
# FND-152 · The company address is a member work account (Microsoft Entra ID) in the company

- kind: finding
- status: approved
- created: 2026-12-12T21:55:06+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T21:55:06+01:00 by reynan
- valid-from: 2026-12-12T21:55:06+01:00
- topic: calendar
- history: 2026-12-12T21:55:06+01:00 reynan via reynan-claude: created
- history: 2026-12-12T21:55:06+01:00 reynan via reynan-claude: approved

## Observation

The company address is a member work account (Microsoft Entra ID) in the company's Microsoft 365 organisation, used for Teams, while its mail runs on the company's own IMAP/SMTP server; whether it has an Exchange Online mailbox (and so a Teams calendar Zephium could read through a Microsoft account) is not known yet

## Evidence

reynan's screenshot of the Microsoft My Account portal (member home, My Groups, Sponsored Guests) 2026-12-12; Zephium fork.sqlite mail account hosts read-only
