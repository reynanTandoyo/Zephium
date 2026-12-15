<!-- dossier-format: 1 -->
# FND-196 · Mail images that use plain http:// addresses can never be shown: only https imag

- kind: finding
- status: approved
- created: 2026-12-15T22:06:54+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T22:06:54+01:00 by reynan
- valid-from: 2026-12-15T22:06:54+01:00
- topic: mail
- history: 2026-12-15T22:06:54+01:00 reynan via reynan-claude: created
- history: 2026-12-15T22:06:54+01:00 reynan via reynan-claude: approved

## Observation

Mail images that use plain http:// addresses can never be shown: only https images are fetched, and the Load images button is hidden when a message has no https image, so the notice says 'Remote images are blocked.' with no way to unblock (seen on an Outlet46 newsletter, policy 'Ask for each message').
