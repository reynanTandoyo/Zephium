<!-- dossier-format: 1 -->
# FND-307 · Fork change: default permissions reach the engine

- kind: finding
- status: approved
- created: 2026-12-26T06:59:19+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T06:59:19+01:00 by reynan
- valid-from: 2026-12-26T06:59:19+01:00
- task: T-1242
- topic: upstream-sync
- history: 2026-12-26T06:59:19+01:00 reynan via reynan-claude: created
- history: 2026-12-26T06:59:19+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: crates/zephium-engine/src/host/default_permissions.rs, desktop/src/default_permissions.rs. Edits: the permission handler in construction.rs passes its answer through answered(); lib.rs exports; setting_set and the start of the store call the desktop module.
