<!-- dossier-format: 1 -->
# DEC-051 · Make chat/session switcher directly visible in Zephium AI panel header

- kind: decision
- status: approved
- created: 2026-12-09T21:42:59+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-09T21:42:59+01:00 by reynan
- valid-from: 2026-12-09T21:42:59+01:00
- topic: ai-apps
- code: frame/src/features/assist/components/AssistPanel.svelte, frame/src/features/assist/components/ChatTabs.svelte, frame/src/features/assist/components/Empty.svelte
- history: 2026-12-09T21:42:59+01:00 reynan via reynan-claude: created
- history: 2026-12-09T21:42:59+01:00 reynan via reynan-claude: approved

## Decision

Surface a dedicated Sessions/History toggle button directly in the Zephium AI panel header (or an inline session switcher dropdown) and hide the empty ChatTabs bar when there are no open tabs, so users can always see and switch between past and active chat sessions.

## Reason

User Windows QA (2026-12-09, batch12, media_1796848928544_43e1bb87.jpg): when session.tabs is empty, the ChatTabs strip shows only a '+' icon on the right and no visible chat/session list; History is hidden inside the '...' menu so users cannot see how to swap between chat sessions.
