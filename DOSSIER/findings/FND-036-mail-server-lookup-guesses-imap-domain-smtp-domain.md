<!-- dossier-format: 1 -->
# FND-036 · Mail server lookup guesses imap.<domain>/smtp.<domain> without falling back to MX host

- kind: finding
- status: approved
- created: 2026-12-09T19:05:48+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T19:05:48+01:00 by reynan
- valid-from: 2026-12-09T19:05:48+01:00
- topic: mail
- code: crates/zephium-mail/src/autoconfig.rs, desktop/src/mail.rs
- history: 2026-12-09T19:05:48+01:00 reynan via reynan-claude: created
- history: 2026-12-09T19:05:48+01:00 reynan via reynan-claude: approved

## Observation

User Windows QA (2026-12-09, batch10, media_1796839513822_2e36e657.png): adding tandoyo@bub-agema.de fell back to imap.bub-agema.de / smtp.bub-agema.de which do not resolve in DNS, while the domain's MX record points directly to bub-agema.de (5.199.242.107).
