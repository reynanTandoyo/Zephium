<!-- dossier-format: 1 -->
# FND-241 · Fork change: chunked mail upload and backend invitation parse (T-1154, T-1156)

- kind: finding
- status: approved
- created: 2026-12-18T16:16:33+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-18T16:16:33+01:00 by reynan
- valid-from: 2026-12-18T16:16:33+01:00
- task: T-1154
- topic: upstream-sync,mail
- history: 2026-12-18T16:16:33+01:00 reynan via reynan-claude: created
- history: 2026-12-18T16:16:33+01:00 reynan via reynan-claude: approved

## Observation

Fork-only: desktop/src/mail_upload.rs (mail_upload_begin/piece/cancel, mail_send_staged, mail_save_draft_staged, mail_schedule_send_staged), frame/src/domain/mail/upload.ts and its test. Upstream edits: desktop/src/mail.rs (wiring, mail_invitation_parse reading the calendar part in the backend), desktop/src/lib.rs (registrations), frame/src/domain/mail/compose.ts and compose.svelte.ts (send in pieces only when the draft does not fit one 64 KiB command), frame/src/domain/mail-invitation/store.svelte.ts (sends message and addresses, not bytes), generated bindings.ts. Reason: vendored wry drops IPC bodies over 64 KiB (FND-224).
