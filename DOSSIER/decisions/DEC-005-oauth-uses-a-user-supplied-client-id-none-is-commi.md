<!-- dossier-format: 1 -->
# DEC-005 · OAuth uses a user-supplied client ID; none is committed

- kind: decision
- status: superseded
- created: 2026-11-26T23:34:13+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:13+01:00 by reynan
- valid-from: 2026-11-26T23:34:13+01:00
- task: T-0034
- standing: yes
- topic: oauth,security
- code: crates/zephium-oauth, docs/fork-oauth.md
- tags: oauth,client-id,gmail,outlook
- related: ASM-002, FND-014, FND-022
- distinct: FND-005, FND-006
- valid-until: 2026-12-03T21:44:46+01:00
- superseded-by: DEC-025
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:13+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related ASM-002
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related FND-014
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — related FND-022
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-005
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-006
- history: 2026-12-03T21:44:46+01:00 reynan via reynan-claude: superseded — by DEC-025

## Decision

OAuth sign-in for Microsoft and Google uses a client ID the person registers and pastes; no client ID or secret is committed or shipped. Setup guide: docs/fork-oauth.md.

## Reason

Shipping a registration would put a secret inside the program.
