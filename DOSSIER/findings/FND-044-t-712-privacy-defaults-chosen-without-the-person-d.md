<!-- dossier-format: 1 -->
# FND-044 · T-712 privacy defaults chosen without the person: decrypted mail is never cached

- kind: finding
- status: approved
- created: 2026-12-11T07:53:34+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T07:53:34+01:00 by reynan
- valid-from: 2026-12-11T07:53:34+01:00
- task: T-712
- topic: mail
- history: 2026-12-11T07:53:34+01:00 reynan via reynan-claude: created
- history: 2026-12-11T07:53:34+01:00 reynan via reynan-claude: approved

## Observation

T-712 privacy defaults chosen without the person: decrypted mail is never cached and is searchable only after Search decrypted mail is switched on (off by default), the Ask panel gets only headers of encrypted mail, remote images are never fetched for encrypted mail, drafts in the server Drafts folder are stored unprotected

## Evidence

desktop/src/mail.rs read_body and Ask path, desktop/src/mail_crypto.rs SETTING_SEARCH, frame ComposeSession.outgoing
