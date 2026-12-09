<!-- dossier-format: 1 -->
# FND-035 · Mail remote images show empty gray squares after clicking Load images (batch10)

- kind: finding
- status: approved
- created: 2026-12-09T19:03:45+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T19:03:45+01:00 by reynan
- valid-from: 2026-12-09T19:03:45+01:00
- topic: mail
- code: frame/src/features/mail/components/ReadingPane.svelte, frame/src/domain/mail/sanitize.ts, desktop/tauri.custom.conf.json
- history: 2026-12-09T19:03:45+01:00 reynan via reynan-claude: created
- history: 2026-12-09T19:03:45+01:00 reynan via reynan-claude: approved

## Observation

User Windows QA (2026-12-09, batch10, media_1796839397480_28b8ebe2.jpg): HTML email body now renders via Shadow DOM, but clicking Load images shows 'Some images were left out: only secure (https) images from public servers are loaded' and all images render as empty gray placeholder boxes (likely blocked by privileged frame CSP img-src or missing proxy/data-URL loading).
