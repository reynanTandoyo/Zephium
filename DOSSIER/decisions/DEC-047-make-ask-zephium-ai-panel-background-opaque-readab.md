<!-- dossier-format: 1 -->
# DEC-047 · Make Ask Zephium AI panel background opaque/readable over Mail and pages

- kind: decision
- status: approved
- created: 2026-12-09T21:38:53+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:38:53+01:00 by reynan
- valid-from: 2026-12-09T21:38:53+01:00
- topic: ai-apps
- code: frame/src/app/panel/PanelApp.svelte, frame/src/features/assist/components/AssistPanel.svelte, frame/src/features/assist/components/assist.css
- history: 2026-12-09T21:38:53+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:38:53+01:00 reynan via reynan-claude: approved

## Decision

Give the Ask Zephium AI panel a much more opaque surface background (or strong blur + high-opacity fill) so underlying Mail/page text does not bleed through and reduce legibility.

## Reason

User Windows QA (2026-12-09, batch12, media_1796848706785_6a5925e8.jpg): the Ask Zephium AI panel is too transparent over Mail, causing folder and message list text behind it to bleed through and hurt readability.
