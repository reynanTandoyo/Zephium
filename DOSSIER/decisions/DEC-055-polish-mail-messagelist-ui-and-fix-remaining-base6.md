<!-- dossier-format: 1 -->
# DEC-055 · Polish Mail MessageList UI and fix remaining base64/QP/CSS snippets

- kind: decision
- status: approved
- created: 2026-12-09T21:48:45+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:48:45+01:00 by reynan
- valid-from: 2026-12-09T21:48:45+01:00
- topic: mail
- code: frame/src/features/mail/components/MessageList.svelte, frame/src/features/mail/components/MailPage.svelte, crates/zephium-mail/src/mime.rs
- history: 2026-12-09T21:48:45+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:48:45+01:00 reynan via reynan-claude: approved

## Decision

Improve Mail MessageList visual hierarchy (clear sender/subject/snippet contrast, subtle row dividers, cleaner unread/thread/attachment badges and spacing) and fix decode_probe_snippet / snippet() in mime.rs so base64, quoted-printable (=20/=DF/=[0-9A-F]{2}), and inline CSS blocks never leak into list snippets.

## Reason

User Windows QA (2026-12-09, batch12, media_1796849272701_e72ab7ee.jpg): even on freshly synced bub-agema.de mail, MessageList still shows raw base64 ('RGVhciBK...'), raw quoted-printable ('=20', '=DF'), and raw CSS ('a { text-decoration: none;...') in snippets, and the list typography/dividers/hierarchy look rough.
