<!-- dossier-format: 1 -->
# FND-257 · The AI apps server offers mail_send, but Ask Zephium's adapter has a tool of the

- kind: finding
- status: approved
- created: 2026-12-24T19:42:18+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-24T19:42:18+01:00 by reynan
- valid-from: 2026-12-24T19:42:18+01:00
- task: T-1175
- topic: ai-apps
- history: 2026-12-24T19:42:18+01:00 reynan via reynan-claude: created
- history: 2026-12-24T19:42:18+01:00 reynan via reynan-claude: approved

## Observation

The AI apps server offers mail_send, but Ask Zephium's adapter has a tool of the same name and wins, because Composite keeps the first member. Replies, forwards and the full card (Cc, In reply to) of T-1083 are never used. The approval still comes first.

## Evidence

Batch 34 live check, 2026-12-24, installed build 10f50961. The card said 'Send an email' with the rows From, To, Subject, Attachments, which is the preview of assist_tools/mail_send.rs.
