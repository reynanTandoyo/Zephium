<!-- dossier-format: 1 -->
# FND-362 · Ask Zephium passes only the text of earlier answers to the model, never the tool

- kind: finding
- status: approved
- created: 2026-12-28T19:28:26+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-28T19:28:26+01:00 by reynan
- valid-from: 2026-12-28T19:28:26+01:00
- task: T-1441
- topic: ai-apps
- history: 2026-12-28T19:28:26+01:00 reynan via reynan-claude: created
- history: 2026-12-28T19:28:26+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium passes only the text of earlier answers to the model, never the tool results (prompt::history_after), so the AI looks up mail accounts and folders again at almost every message. Measured in one chat on 2026-12-28: accounts listed 4 times, folders 3 times.
