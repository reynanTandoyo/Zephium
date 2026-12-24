<!-- dossier-format: 1 -->
# FND-267 · The live runner reaches the float window: ui.float() uses panel_port, a third lo

- kind: finding
- status: approved
- created: 2026-12-25T00:44:05+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T00:44:05+01:00 by reynan
- valid-from: 2026-12-25T00:44:05+01:00
- task: T-1185
- topic: testing
- history: 2026-12-25T00:44:05+01:00 reynan via reynan-claude: created
- history: 2026-12-25T00:44:05+01:00 reynan via reynan-claude: approved

## Observation

The live runner reaches the float window: ui.float() uses panel_port, a third loopback port that only --qa-control opens. A German approval card with local time, the dot on the compact rail and Stop in the tab menu work in the installed app.

## Evidence

Batch 36 live check, 2026-12-25, build f7e2e8e36, 13 of 13 checks.
