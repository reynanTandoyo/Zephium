<!-- dossier-format: 1 -->
# DEC-043 · Fix thin white strip on empty HTML email in ReadingPane

- kind: decision
- status: approved
- created: 2026-12-09T20:32:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T20:32:59+01:00 by reynan
- valid-from: 2026-12-09T20:32:59+01:00
- topic: mail
- code: frame/src/features/mail/components/ReadingPane.svelte
- history: 2026-12-09T20:32:59+01:00 reynan via reynan-claude: created
- history: 2026-12-09T20:32:59+01:00 reynan via reynan-claude: approved

## Decision

Avoid rendering a thin white strip for empty HTML email bodies in ReadingPane (either treat whitespace/br-only HTML bodies as empty or fill/size the message body container cleanly).

## Reason

User Windows QA (2026-12-09, batch11, media_1796844757520_cc74edff.jpg): an empty HTML message (e.g. attachment-only email) renders as a thin white horizontal bar at the top of the dark ReadingPane because the HTML iframe has a white background and shrinks to one-line height.
