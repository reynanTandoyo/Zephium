<!-- dossier-format: 1 -->
# FND-137 · Zephium treats Claude Code Haiku as Haiku 4.5 though it runs Haiku 5.5

- kind: finding
- status: approved
- created: 2026-12-11T22:49:32+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T22:49:32+01:00 by reynan
- valid-from: 2026-12-11T22:49:32+01:00
- task: T-775
- topic: ai-apps
- history: 2026-12-11T22:49:32+01:00 reynan via reynan-claude: created
- history: 2026-12-11T22:49:32+01:00 reynan via reynan-claude: approved

## Observation

Claude Code 2.1.341's 'haiku' alias runs claude-haiku-5-5 (1M window, effort low-max), but Zephium still treats Claude Code Haiku as Haiku 4.5: no Effort menu, 200K window, and the Anthropic API catalog has no Haiku 5.5. Seen 2026-12-11 on installed batch15; task T-775.
