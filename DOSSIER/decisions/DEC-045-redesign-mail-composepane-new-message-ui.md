<!-- dossier-format: 1 -->
# DEC-045 · Redesign Mail ComposePane (New message) UI

- kind: decision
- status: approved
- created: 2026-12-09T21:36:24+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:36:24+01:00 by reynan
- valid-from: 2026-12-09T21:36:24+01:00
- topic: mail
- code: frame/src/features/mail/components/ComposePane.svelte, frame/src/features/mail/components/AddressField.svelte
- history: 2026-12-09T21:36:24+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:36:24+01:00 reynan via reynan-claude: approved

## Decision

Redesign ComposePane into a clean, modern email composer layout (compact inline From/To/Subject rows with subtle dividers, inline Cc/Bcc toggle pills on the To row, edge-to-edge borderless message body editor, and a polished Send / Save draft / Attach action bar).

## Reason

User Windows QA (2026-12-09, batch12, media_1796848550791_0b4be8db.png): current ComposePane looks like a raw stacked form (full-width pill boxes, centered Add Cc and Bcc link, giant rounded textarea box); user requested a cleaner, modern compose UI.
