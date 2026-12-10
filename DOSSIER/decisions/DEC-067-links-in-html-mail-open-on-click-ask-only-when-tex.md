<!-- dossier-format: 1 -->
# DEC-067 · Links in HTML mail open on click; ask only when text and target disagree

- kind: decision
- status: approved
- created: 2026-12-10T08:40:38+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-10T08:40:38+01:00 by reynan
- valid-from: 2026-12-10T08:40:38+01:00
- task: T-731
- topic: mail,security
- code: frame/src/features/mail/components/ReadingPane.svelte, frame/src/domain/mail/sanitize.ts
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: created
- history: 2026-12-10T08:40:38+01:00 reynan via reynan-claude: approved

## Decision

Links and buttons inside an HTML email are directly clickable in the reading pane and open in a new Zephium tab, like Gmail or Outlook. Hovering shows the real address. Only when the visible link text names a different web address than the real target (a phishing sign) does Zephium ask first. No script from the mail ever runs; the sanitiser stays the boundary. The fork rules row and docs/fork-mail-reading-pane.md are updated to the shadow-root reading pane in the same change.

## Reason

reynan (2026-12-10) left the choice to the agent and wants Mail to simply work; the inert-links rule only existed because the old sandboxed iframe could not report clicks, and commit 49ab4e758 replaced it with a shadow root.

## Rejected

Keep links inert with a list below the message: what reynan reported as broken. Confirm every click: an extra step on every newsletter and sign-in mail.
