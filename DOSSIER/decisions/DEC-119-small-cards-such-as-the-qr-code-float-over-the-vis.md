<!-- dossier-format: 1 -->
# DEC-119 · Small cards such as the QR code float over the visible page in their own native window

- kind: decision
- status: approved
- created: 2026-12-16T21:52:20+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-16T21:52:20+01:00 by reynan
- valid-from: 2026-12-16T21:52:20+01:00
- task: T-1114
- topic: modes
- history: 2026-12-16T21:52:20+01:00 reynan via reynan-claude: created
- history: 2026-12-16T21:52:20+01:00 reynan via reynan-claude: approved

## Decision

The QR card, and later other small cards, float over the visible web page in their own small native window (one reused 'float' window, centred over the page, closing on Escape, outside click, tab switch or window move); the page never leaves the screen for them.

## Reason

reynan 2026-12-16, after hearing that the frame cannot draw over a native page view: 'ok then maybe you develop a floating window/card first?' He chose this over showing the QR in the sidebar.

## Rejected

QR card inside the Site information card in the sidebar (ASM-021): quick, but not where reynan wants it.
