<!-- dossier-format: 1 -->
# DEC-005 · OAuth uses a user-supplied client ID; none is committed

- kind: decision
- status: approved
- created: 2026-11-26T23:34:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:13+01:00 by reynan
- valid-from: 2026-11-26T23:34:13+01:00
- task: T-0034
- standing: yes
- topic: oauth,security
- code: crates/zephium-oauth, docs/fork-oauth.md
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: approved

## Decision

OAuth sign-in for Microsoft and Google uses a client ID the person registers and pastes; no client ID or secret is committed or shipped. Setup guide: docs/fork-oauth.md.

## Reason

Shipping a registration would put a secret inside the program.
