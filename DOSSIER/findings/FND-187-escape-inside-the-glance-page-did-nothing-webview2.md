<!-- dossier-format: 1 -->
# FND-187 · Escape inside the Glance page did nothing: WebView2 keeps the key in the page

- kind: finding
- status: approved
- created: 2026-12-15T01:35:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T01:35:11+01:00 by reynan
- valid-from: 2026-12-15T01:35:11+01:00
- task: T-948
- topic: modes
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: created
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: approved

## Observation

Escape inside the Glance page did nothing: WebView2 keeps the key in the page

## Evidence

Live QA 2026-12-15: Escape with focus in the Glance page did not close it. Fixed with an accelerator check (GLANCE_ESCAPE -> Command::GlanceEscape).
