<!-- dossier-format: 1 -->
# FND-038 · NordVPN extension missing beside Bitwarden when master VPN extensions switch is off

- kind: finding
- status: approved
- created: 2026-12-09T19:07:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T19:07:51+01:00 by reynan
- valid-from: 2026-12-09T19:07:51+01:00
- topic: security
- code: frame/src/features/settings/components/VpnGroup.svelte, frame/src/features/dock/components/ToolShelf.svelte
- history: 2026-12-09T19:07:51+01:00 reynan via reynan-claude: created
- history: 2026-12-09T19:07:51+01:00 reynan via reynan-claude: approved

## Observation

User Windows QA (2026-12-09, batch10, media_1796839579808_0c00085d.png, media_1796839639937_c93fffff.png): NordVPN card shows ON while the top-right master 'VPN extensions' switch is OFF, so NordVPN does not appear beside the Bitwarden icon in the extension bar above Essentials.
