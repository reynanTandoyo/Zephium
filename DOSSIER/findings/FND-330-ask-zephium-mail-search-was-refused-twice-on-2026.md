<!-- dossier-format: 1 -->
# FND-330 · Ask Zephium: mail_search was refused twice on 2026-12-26 with 'The arguments of

- kind: finding
- status: approved
- created: 2026-12-26T19:42:17+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-26T19:42:17+01:00 by reynan
- valid-from: 2026-12-26T19:42:17+01:00
- task: T-1291
- topic: ai-apps
- history: 2026-12-26T19:42:17+01:00 reynan via reynan-claude: created
- history: 2026-12-26T19:42:17+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium: mail_search was refused twice on 2026-12-26 with 'The arguments of this call are not valid' (41 bytes in the log); the card then shows the raw tool name instead of its label, and the log names neither the reason nor the tool

## Evidence

zephium-diagnostics.log, app_tool name=mail_search verdict=refused, result_bytes=41; app_run.rs card() and refuse()
