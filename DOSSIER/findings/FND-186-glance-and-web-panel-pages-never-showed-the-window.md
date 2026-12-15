<!-- dossier-format: 1 -->
# FND-186 · Glance and web panel pages never showed: the Windows stage only revealed pages i

- kind: finding
- status: approved
- created: 2026-12-15T01:35:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T01:35:11+01:00 by reynan
- valid-from: 2026-12-15T01:35:11+01:00
- task: T-948
- topic: modes
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: created
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: approved

## Observation

Glance and web panel pages never showed: the Windows stage only revealed pages in the split tree, and overlay pages are not in it

## Evidence

Live QA 2026-12-15 on af9a16841: log glance outcome=opened and web-panel outcome=opened, but no page in the UIA tree; placement_may_reveal required tree.contains(id) and a not-hidden stage. Fixed in stage.rs; overlay pages now log overlay: page lines.
