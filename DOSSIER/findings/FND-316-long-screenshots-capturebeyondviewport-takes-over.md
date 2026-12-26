<!-- dossier-format: 1 -->
# FND-316 · Long screenshots: captureBeyondViewport takes over 70 s even for a 2,000 px piec

- kind: finding
- status: approved
- created: 2026-12-26T12:12:37+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T12:12:37+01:00 by reynan
- valid-from: 2026-12-26T12:12:37+01:00
- task: T-1255
- topic: modes
- history: 2026-12-26T12:12:37+01:00 reynan via reynan-claude: created
- history: 2026-12-26T12:12:37+01:00 reynan via reynan-claude: approved

## Observation

Long screenshots: captureBeyondViewport takes over 70 s even for a 2,000 px piece of Wikipedia Germany (34,970 px). With Emulation.setDeviceMetricsOverride to a tall viewport, scrolling and plain captures, the whole page takes 2.2 s in 8,000 px pieces; joined at full size 0.7 s, 11.5 MB. The scroll position must be put back.

## Evidence

target/plan33/p48b.mjs and p48c.mjs 2026-12-26, headless Chromium
