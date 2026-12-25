<!-- dossier-format: 1 -->
# FND-279 · WebView2 moves a page inside its native frame when an extension page calls chrom

- kind: finding
- status: approved
- created: 2026-12-25T17:48:44+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-25T17:48:44+01:00 by reynan
- valid-from: 2026-12-25T17:48:44+01:00
- task: T-1190
- topic: modes
- history: 2026-12-25T17:48:44+01:00 reynan via reynan-claude: created
- history: 2026-12-25T17:48:44+01:00 reynan via reynan-claude: approved

## Observation

WebView2 moves a page inside its native frame when an extension page calls chrome.windows.update with a size; Bitwarden's popout asks for width 480 as it loads. Zephium drops placement requests of extension pages (windows/page-windows.js)

## Evidence

Native window list before: content at 1748,440 for a frame at 874,220; after: same place. Live 2026-12-25 on build e027e1bd: floats at 480 x 640, Close, Escape, clicks elsewhere, another app in front and two fresh starts pass. Open: once, on the first start after the install, the page closed itself after about 10 s ('ended Error'); not seen again in six tries.
