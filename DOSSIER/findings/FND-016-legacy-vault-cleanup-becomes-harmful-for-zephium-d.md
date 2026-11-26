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
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:35:27+01:00 reynan via reynan-claude: approved

## Observation

After the upstream merge the vault namespacing (0d2bf70d1) makes desktop/src/legacy_vault.rs a no-op for Zephium Custom; for the dev identity, which keeps plain names, it could delete the installed official app sign-in app.zephium.account. It is to be removed (T-152).

## Evidence

upstream-merge-report.md section 3.2
