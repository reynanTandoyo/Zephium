<!-- dossier-format: 1 -->
# FND-188 · The screenshot chooser and editor drew behind the native page

- kind: finding
- status: approved
- created: 2026-12-15T01:35:11+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-15T01:35:11+01:00 by reynan
- valid-from: 2026-12-15T01:35:11+01:00
- task: T-951
- topic: modes
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: created
- history: 2026-12-15T01:35:11+01:00 reynan via reynan-claude: approved

## Observation

The screenshot chooser and editor drew behind the native page

## Evidence

Live QA 2026-12-15: only the toolbar strip over the sidebar was visible. Fixed: the screenshot store holds the chrome modal (page off screen) while choosing or editing; capture waits for chromeModalSettled.
