<!-- dossier-format: 1 -->
# DEC-009 · Zephium account and hosted Zephium AI removed; keep deprecated serde variants

- kind: decision
- status: approved
- created: 2026-11-26T23:34:14+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-11-26T23:34:14+01:00 by reynan
- valid-from: 2026-11-26T23:34:14+01:00
- task: T-0007
- standing: yes
- topic: account-removal,upstream-sync
- code: crates/zephium-core/src/work/model.rs, desktop/src/legacy_vault.rs
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved

## Decision

The Zephium account and the hosted Zephium AI (Cloud) provider are removed and stay deleted across upstream merges. Deprecated serde variants (WorkModelProvider::Cloud, hosted WorkModelFaultV1, PageAssistCostV1::Hosted, HostedRefusal) are kept, never produced, so saved runs still load. zephium-app work_account* stays: it handles website account approvals, not the Zephium account.

## Reason

The fork does not use the Zephium cloud account (identity, plan, billing on api.zephium.app); browser settings are local.
