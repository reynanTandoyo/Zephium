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
- tags: account,hosted-ai,serde,upstream-merge
- related: FND-016, FND-019
- distinct: DEC-003
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: created
- history: 2026-11-26T23:34:14+01:00 reynan via reynan-claude: approved
- history: 2026-12-01T21:03:44+01:00 reynan via reynan-claude: changed — field tags
- history: 2026-12-01T21:03:45+01:00 reynan via reynan-claude: changed — related FND-016
- history: 2026-12-01T21:04:00+01:00 reynan via reynan-claude: changed — related FND-019
- history: 2026-12-01T21:04:08+01:00 reynan via reynan-claude: changed — distinct DEC-003

## Decision

The Zephium account and the hosted Zephium AI (Cloud) provider are removed and stay deleted across upstream merges. Deprecated serde variants (WorkModelProvider::Cloud, hosted WorkModelFaultV1, PageAssistCostV1::Hosted, HostedRefusal) are kept, never produced, so saved runs still load. zephium-app work_account* stays: it handles website account approvals, not the Zephium account.

## Reason

The fork does not use the Zephium cloud account (identity, plan, billing on api.zephium.app); browser settings are local.
