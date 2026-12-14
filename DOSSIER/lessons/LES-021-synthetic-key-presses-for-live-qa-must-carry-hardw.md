<!-- dossier-format: 1 -->
# LES-021 · Synthetic key presses for live QA must carry hardware scan codes (keybd_event wi

- kind: lesson
- status: draft
- created: 2026-12-14T06:03:56+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- task: T-939
- topic: testing
- history: 2026-12-14T06:03:56+01:00 reynan via reynan-claude: created

## Statement

Synthetic key presses for live QA must carry hardware scan codes (keybd_event with MapVirtualKey, or SendInput with scan codes). Without them KeyboardEvent.code is empty, the chrome's acceleratorFrom names no shortcut, and every app shortcut looks broken while the browser chrome has focus; page focus still works because native matches virtual keys.

## Valid for

Live QA of Zephium on Windows driven by scripted keyboard input (keybd_event/SendKeys helpers)

## Evidence

2026-12-14 probe build: chrome logged probe.key.unnamed for Ctrl+H sent without scan codes; the same chord with scan codes logged hit.Ctrl+KeyH.tool.history and opened History
