<!-- dossier-format: 1 -->
# FND-303 · Fork change: optional block lists are fitted, not refused

- kind: finding
- status: approved
- created: 2026-12-26T05:52:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T05:52:46+01:00 by reynan
- valid-from: 2026-12-26T05:52:46+01:00
- task: T-1235
- topic: upstream-sync
- history: 2026-12-26T05:52:46+01:00 reynan via reynan-claude: created
- history: 2026-12-26T05:52:46+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: crates/zephium-blocker/src/optional_fit.rs, desktop/src/blocker_lists.rs. Edits: limits in cosmetics.rs (MAX_RULES 120,000, scope predicates 150,000, own limit for the generic index), accessors in worker.rs, replace_with_optional_sources in zephium-blocker-service, addresses in zephium-update-transport/official_filters.rs, host_rules in optional_lists.rs, note_protection in shell/blocker.rs.
