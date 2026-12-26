<!-- dossier-format: 1 -->
# LES-018 · On Windows, a site's camera/microphone/location question is WebView2's own popup

- kind: lesson
- status: approved
- created: 2026-12-13T09:44:58+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: testing
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-13T09:44:58+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

On Windows, a site's camera/microphone/location question is WebView2's own popup window, not part of Zephium's window: Orca window screenshots and the accessibility tree do not show it. Capture the whole screen (CopyFromScreen) when checking permission prompts.

## Valid for

Windows QA of WebView2 permission prompts in Zephium with Orca computer-use

## Evidence

FND-169 / T-810, 2026-12-13 full-screen capture on the installed build
