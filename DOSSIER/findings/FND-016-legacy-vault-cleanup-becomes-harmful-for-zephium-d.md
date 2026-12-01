<!-- dossier-format: 1 -->
# FND-016 · legacy_vault cleanup becomes harmful for Zephium Dev after the merge

- kind: finding
- status: approved
- created: 2026-11-26T23:35:27+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:35:27+01:00 by reynan
- valid-from: 2026-11-26T23:35:27+01:00
- task: T-152
- topic: vault,upstream-sync,account-removal
- code: desktop/src/legacy_vault.rs
- tags: legacy-vault,zephium-dev,credential-manager
- related: FND-026, DEC-009, DEC-007
- distinct: FND-014
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-026
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related DEC-009
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related DEC-007
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — distinct FND-014

## Observation

After the upstream merge the vault namespacing (0d2bf70d1) makes desktop/src/legacy_vault.rs a no-op for Zephium Custom; for the dev identity, which keeps plain names, it could delete the installed official app sign-in app.zephium.account. It is to be removed (T-152).

## Evidence

upstream-merge-report.md section 3.2
