<!-- dossier-format: 1 -->
# FND-202 · The QR card opened from the page right-click menu (page.qr) shows over an empty

- kind: finding
- status: approved
- created: 2026-12-16T20:55:15+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T20:55:15+01:00 by reynan
- valid-from: 2026-12-16T20:55:15+01:00
- task: T-1104
- topic: modes
- rests-on: ASM-021
- history: 2026-12-16T20:55:15+01:00 reynan via reynan-claude: created
- history: 2026-12-16T20:55:15+01:00 reynan via reynan-claude: approved
- history: 2026-12-16T21:52:28+01:00 reynan via reynan-claude: changed — rests on ASM-021

## Observation

The QR card opened from the page right-click menu (page.qr) shows over an empty wallpaper: the page and the sidebar's address field and tab list disappear while it is open; the Site information card keeps both visible

## Evidence

Batch 25 live check on build ef0bc3d9: page menu > Show QR Code on example.org, window screenshot; log 'engine: page menu chose page.qr'
