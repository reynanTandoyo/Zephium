<!-- dossier-format: 1 -->
# DEC-040 · Add show/hide password toggle to account password fields

- kind: decision
- status: approved
- created: 2026-12-09T20:27:16+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T20:27:16+01:00 by reynan
- valid-from: 2026-12-09T20:27:16+01:00
- topic: mail
- code: frame/src/features/accounts/components/AddAccountForm.svelte, frame/src/features/mail/components/AccountEditor.svelte
- history: 2026-12-09T20:27:16+01:00 reynan via reynan-claude: created
- history: 2026-12-09T20:27:16+01:00 reynan via reynan-claude: approved

## Decision

Add a show/hide visibility toggle button inside password text fields (starting with AddAccountForm / AccountEditor) so users can inspect typed passwords before testing or saving.

## Reason

User Windows QA (2026-12-09, batch11, media_1796844390119_f48fc04a.png): requested a hide/view eye toggle on the password text field in Add your email account.
