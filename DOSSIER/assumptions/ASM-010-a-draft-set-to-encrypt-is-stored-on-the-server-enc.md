<!-- dossier-format: 1 -->
# ASM-010 · A draft set to Encrypt is stored on the server encrypted to the sender's own key

- kind: assumption
- status: approved
- created: 2026-12-11T10:06:23+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-11T10:06:23+01:00 by reynan
- valid-from: 2026-12-11T10:06:23+01:00
- state: open
- task: T-751
- topic: security
- history: 2026-12-11T10:06:23+01:00 reynan via reynan-claude: created
- history: 2026-12-11T10:06:23+01:00 reynan via reynan-claude: approved

## Assumption

A draft set to Encrypt is stored on the server encrypted to the sender's own key only, unsigned; without an own key it is not stored at all and autosave reports failure; a sign-only draft is stored as plain text

## Reason

T-751 forbids readable text on the server; signing a text that will still change proves nothing
