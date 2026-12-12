<!-- dossier-format: 1 -->
# FND-154 · Live check of batch17 on the installed build: a site's camera use shows a red ba

- kind: finding
- status: approved
- created: 2026-12-12T22:05:46+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-12T22:05:46+01:00 by reynan
- valid-from: 2026-12-12T22:05:46+01:00
- task: T-795
- topic: security
- history: 2026-12-12T22:05:46+01:00 reynan via reynan-claude: created
- history: 2026-12-12T22:05:46+01:00 reynan via reynan-claude: approved

## Observation

Live check of batch17 on the installed build: a site's camera use shows a red badge on the tab and address field (T-781), Automatic picks the built-in HP True Vision camera rather than the Phone Link camera, and a camera picked in the site panel is kept after reload (T-787); the device list looks unfinished (cut names, raw USB ids, native popup)

## Evidence

agent QA on webrtc.github.io getUserMedia sample, installed Zephium Custom 1.0.5 batch17, 2026-12-12
