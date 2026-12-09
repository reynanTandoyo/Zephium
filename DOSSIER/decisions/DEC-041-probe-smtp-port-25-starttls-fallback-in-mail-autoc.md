<!-- dossier-format: 1 -->
# DEC-041 · Probe SMTP port 25 STARTTLS fallback in mail autoconfig

- kind: decision
- status: approved
- created: 2026-12-09T20:29:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T20:29:22+01:00 by reynan
- valid-from: 2026-12-09T20:29:22+01:00
- topic: mail
- code: crates/zephium-mail/src/autoconfig.rs
- history: 2026-12-09T20:29:22+01:00 reynan via reynan-claude: created
- history: 2026-12-09T20:29:22+01:00 reynan via reynan-claude: approved

## Decision

Extend probe_domain_endpoints in crates/zephium-mail/src/autoconfig.rs to fall back to SMTP port 25 (STARTTLS) when ports 465 and 587 fail, and keep discovered IMAP/SMTP endpoints rather than discarding a working IMAP endpoint when SMTP probing fails.

## Reason

User Windows QA (2026-12-09, batch11, media_1796844439927_f8ba8a49.png, media_1796844511416_c2945903.png): bub-agema.de exposes IMAP 993/143 and SMTP 25 STARTTLS (ports 465/587 time out), so probe_domain_endpoints failed because it only probed 465/587.
