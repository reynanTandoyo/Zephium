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
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:26+01:00 reynan via reynan-claude: approved

## Observation

Windows Credential Manager allows about 2,560 bytes per entry, so OAuth records over 2 KiB are split over generation chunk entries behind a ZCH2 header; a new record goes to the other generation so a failed write leaves the old record whole.

## Evidence

CLAUDE.md fork table, OAuth row; commit 08b3dba35
