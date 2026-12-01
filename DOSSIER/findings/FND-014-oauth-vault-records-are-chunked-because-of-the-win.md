<!-- dossier-format: 1 -->
# FND-014 · OAuth vault records are chunked because of the Windows entry size limit

- kind: finding
- status: approved
- created: 2026-11-26T23:35:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:26+01:00 by reynan
- valid-from: 2026-11-26T23:35:26+01:00
- task: T-079
- topic: vault,oauth
- code: crates/zephium-oauth/src/vault.rs
- tags: credential-manager,oauth,chunking
- distinct: DEC-007, FND-026, FND-001, FND-016, FND-006, FND-022
- related: DEC-005
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — distinct DEC-007
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-026
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-001
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-016
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — related DEC-005
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-006
- history: 2026-12-01T21:04:15+01:00 reynan via reynan-claude: changed — distinct FND-022

## Observation

Windows Credential Manager allows about 2,560 bytes per entry, so OAuth records over 2 KiB are split over generation chunk entries behind a ZCH2 header; a new record goes to the other generation so a failed write leaves the old record whole.

## Evidence

CLAUDE.md fork table, OAuth row; commit 08b3dba35
