<!-- dossier-format: 1 -->
# FND-037 · Settings Add extension button returns to previous non-Browse mode instead of Browse

- kind: finding
- status: approved
- created: 2026-12-09T19:07:51+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T19:07:51+01:00 by reynan
- valid-from: 2026-12-09T19:07:51+01:00
- topic: modes
- code: frame/src/features/settings/components/VpnGroup.svelte, frame/src/features/settings/components/PasswordManagersGroup.svelte
- history: 2026-12-09T19:07:51+01:00 reynan via reynan-claude: created
- history: 2026-12-09T19:07:51+01:00 reynan via reynan-claude: approved

## Observation

User Windows QA (2026-12-09, batch10): clicking 'Add a VPN extension...' in Settings after coming from Calendar opens the Chrome Web Store tab behind Calendar instead of switching to Browse mode.
