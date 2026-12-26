<!-- dossier-format: 1 -->
# LES-017 · On Windows, switch an extension's native worker off (native::enable(false)) befo

- kind: lesson
- status: approved
- created: 2026-12-13T08:49:03+01:00
- author: reynan
- via: reynan-claude
- confidence: measured
- topic: security
- approved: 2026-12-26T09:25:56+01:00 by reynan
- valid-from: 2026-12-26T09:25:56+01:00
- history: 2026-12-13T08:49:03+01:00 reynan via reynan-claude: created
- history: 2026-12-26T09:25:56+01:00 reynan via reynan-claude: approved

## Statement

On Windows, switch an extension's native worker off (native::enable(false)) before closing its extension view; after the view is closed the call fails with 0x8000FFFF and every close becomes unclean. Shutdown reasons from the engine go to stderr (zephium.log), which the next start overwrites, so read zephium.log right after a close.

## Valid for

Windows WebView2 extension shutdown in crates/zephium-engine/src/host/webext_windows.rs forget_windows_extensions

## Evidence

FND-168: live close of Zephium Custom 1.0.5 on Windows 11, 2026-12-13
