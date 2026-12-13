<!-- dossier-format: 1 -->
# FND-145 · On Windows a site in Zephium can get the phone camera instead of the laptop came

- kind: finding
- status: approved
- created: 2026-12-12T13:32:17+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T13:32:17+01:00 by reynan
- valid-from: 2026-12-12T13:32:17+01:00
- task: T-787
- topic: security
- history: 2026-12-12T13:32:17+01:00 reynan via reynan-claude: created
- history: 2026-12-12T13:32:17+01:00 reynan via reynan-claude: approved

## Observation

On Windows a site in Zephium can get the phone camera instead of the laptop camera, because Zephium has no camera choice

## Evidence

Teams Essential call 2026-12-12 (reynan saw the phone image); Get-PnpDevice: HP True Vision FHD Camera plus Windows Virtual Camera Device from Phone Link (CrossDeviceService running); no device selection code in the repo
