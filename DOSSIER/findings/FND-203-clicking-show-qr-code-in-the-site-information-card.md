<!-- dossier-format: 1 -->
# FND-203 · Clicking 'Show QR Code' in the Site information card closes the card and no QR c

- kind: finding
- status: approved
- created: 2026-12-16T20:55:15+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T20:55:15+01:00 by reynan
- valid-from: 2026-12-16T20:55:15+01:00
- task: T-1105
- topic: modes
- rests-on: ASM-021
- history: 2026-12-16T20:55:15+01:00 reynan via reynan-claude: created
- history: 2026-12-16T20:55:15+01:00 reynan via reynan-claude: approved
- history: 2026-12-16T21:52:28+01:00 reynan via reynan-claude: changed — rests on ASM-021

## Observation

Clicking 'Show QR Code' in the Site information card closes the card and no QR card opens (seen twice in a row)

## Evidence

Batch 25 live check on build ef0bc3d9, example.org: Site information > Show QR Code, accessibility tree has no 'QR code for this page' afterwards; same result on retry
