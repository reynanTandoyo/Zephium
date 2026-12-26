<!-- dossier-format: 1 -->
# FND-304 · The default permission choices in Settings are stored but never read; no Rust co

- kind: finding
- status: approved
- created: 2026-12-26T06:51:55+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T06:51:55+01:00 by reynan
- valid-from: 2026-12-26T06:51:55+01:00
- task: T-1242
- topic: security
- history: 2026-12-26T06:51:55+01:00 reynan via reynan-claude: created
- history: 2026-12-26T06:51:55+01:00 reynan via reynan-claude: approved

## Observation

The default permission choices in Settings are stored but never read; no Rust code uses permissions.default.*

## Evidence

Search through all crates, 2026-12-26
