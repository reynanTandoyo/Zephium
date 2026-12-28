<!-- dossier-format: 1 -->
# FND-361 · Closing the Ask Zephium panel stops a running answer on purpose: the last releas

- kind: finding
- status: approved
- created: 2026-12-28T19:27:36+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T19:27:36+01:00 by reynan
- valid-from: 2026-12-28T19:27:36+01:00
- task: T-1440
- topic: ai-apps
- history: 2026-12-28T19:27:36+01:00 reynan via reynan-claude: created
- history: 2026-12-28T19:27:36+01:00 reynan via reynan-claude: approved

## Observation

Closing the Ask Zephium panel stops a running answer on purpose: the last release of the shared session calls pageAssistClose, which cancels the Space's answer (log: end cancelled reason=Stopped).
