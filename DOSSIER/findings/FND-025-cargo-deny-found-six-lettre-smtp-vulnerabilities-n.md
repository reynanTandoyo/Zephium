<!-- dossier-format: 1 -->
# FND-025 · cargo deny found six lettre SMTP vulnerabilities, now fixed

- kind: finding
- status: approved
- created: 2026-11-27T17:44:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-27T17:44:46+01:00 by reynan
- valid-from: 2026-11-27T17:44:46+01:00
- task: T-053
- topic: security,mail
- code: crates/zephium-mail
- tags: lettre,deny,security,smtp
- related: FND-013
- distinct: FND-011, DEC-004, FND-015, DEC-017
- history: 2026-11-27T17:44:46+01:00 reynan via reynan-claude: created
- history: 2026-11-27T17:44:46+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-013
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct FND-011
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct DEC-004
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-015
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct DEC-017

## Observation

First cargo deny run on the fork (main 2021fffa4, cargo-deny 0.22.2): licences, bans and sources pass. Advisories found 6 vulnerabilities in lettre 0.11.23 (SMTP STARTTLS reply injection, missing dot-stuffing, quoted local part misrouting, three DoS), fixed by lettre 0.11.24; url and cookie advisories that the upstream merge fixes; and unmaintained pin-utils (via async-imap), chrono and chrono-tz (via rrule and zephium-calendar).

## Evidence

cargo deny --locked check 2026-11-27; commit 8235ee7bf
