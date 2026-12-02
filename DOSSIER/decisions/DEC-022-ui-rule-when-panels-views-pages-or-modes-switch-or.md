<!-- dossier-format: 1 -->
# DEC-022 · UI rule: when panels, views, pages or modes switch, or a control appears, the co

- kind: decision
- status: approved
- created: 2026-12-02T07:46:33+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-02T07:46:33+01:00 by reynan
- valid-from: 2026-12-02T07:46:33+01:00
- topic: modes
- history: 2026-12-02T07:46:33+01:00 reynan via reynan-claude: created
- history: 2026-12-02T07:46:33+01:00 reynan via reynan-claude: approved

## Decision

UI rule: when panels, views, pages or modes switch, or a control appears, the container and background stay constant and only the inside changes; nothing may move, resize or jiggle

## Reason

The person finds moving or jiggling containers annoying; example: the Remove from Zephium button pushes the whole tab list down

## Rejected

Animating the container's size or position, and inserting extra rows that shift neighbours
