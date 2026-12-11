<!-- dossier-format: 1 -->
# FND-124 · Ask Zephium history was empty on installed batch14 because the only Ask conversa

- kind: finding
- status: approved
- created: 2026-12-11T09:24:02+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T09:24:02+01:00 by reynan
- valid-from: 2026-12-11T09:24:02+01:00
- task: T-678
- topic: ai-apps
- history: 2026-12-11T09:24:02+01:00 reynan via reynan-claude: created
- history: 2026-12-11T09:24:02+01:00 reynan via reynan-claude: approved

## Observation

Ask Zephium history was empty on installed batch14 because the only Ask conversation in that profile was started from Mail, and mail chats are never saved (T-492)

## Evidence

Read-only count of the Custom profile fork.sqlite on 2026-12-11: assist_sessions=0, assist_messages=0; zephium-diagnostics.log shows one Ask conversation (mail_attach ok, claude-code/haiku) and no 'conversation not stored' note
