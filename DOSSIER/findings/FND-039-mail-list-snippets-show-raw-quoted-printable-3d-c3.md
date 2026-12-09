<!-- dossier-format: 1 -->
# FND-039 · Mail list snippets show raw quoted-printable (=3D, =C3=BC) and base64 text

- kind: finding
- status: approved
- created: 2026-12-09T19:11:18+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T19:11:18+01:00 by reynan
- valid-from: 2026-12-09T19:11:18+01:00
- topic: mail
- code: crates/zephium-mail/, desktop/src/mail.rs
- history: 2026-12-09T19:11:18+01:00 reynan via reynan-claude: created
- history: 2026-12-09T19:11:18+01:00 reynan via reynan-claude: approved

## Observation

User Windows QA (2026-12-09, batch10, media_1796839397480_28b8ebe2.jpg): left message list snippets show undecoded quoted-printable ('Sicherheitshinweis=0A=3D=3D=3D...', 'Vielen Dank f=C3=BCr deinen Einkauf') and raw base64 ('ICBIaSBSZXluYW4sDQoN...').
