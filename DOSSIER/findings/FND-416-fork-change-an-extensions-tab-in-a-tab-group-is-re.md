<!-- dossier-format: 1 -->
# FND-416 · Fork change: an Extensions tab in a tab group is restored (T-1627)

- kind: finding
- status: approved
- created: 2027-01-02T09:25:54+01:00
- author: reynan
- via: reynan-claude
- approved: 2027-01-02T09:25:54+01:00 by reynan
- valid-from: 2027-01-02T09:25:54+01:00
- task: T-1627
- topic: upstream-sync
- history: 2027-01-02T09:25:54+01:00 reynan via reynan-claude: created
- history: 2027-01-02T09:25:54+01:00 reynan via reynan-claude: approved

## Observation

Fork-only behaviour in the upstream file crates/zephium-core/src/session.rs: restore keeps a browser-owned tab (Extensions) that has a parent, so one in a tab group survives a restart. Upstream drops it, as it has no tab groups. Merge note: keep the condition without i.parent.is_some() and the test an_extensions_tab_in_a_group_survives_a_restart.

## Evidence

commit 0900c2770
