<!-- dossier-format: 1 -->
# FND-388 · Localhost pages lost the site panel with T-1557

- kind: finding
- status: approved
- created: 2026-12-29T16:41:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-29T16:41:16+01:00 by reynan
- valid-from: 2026-12-29T16:41:16+01:00
- task: T-1570
- topic: modes
- history: 2026-12-29T16:41:16+01:00 reynan via reynan-claude: created
- history: 2026-12-29T16:41:16+01:00 reynan via reynan-claude: approved

## Observation

Live check 2026-12-29: addressSecurity 'none' also means 'no website' in AddressField.svelte, so the site panel is missing on http://localhost.
