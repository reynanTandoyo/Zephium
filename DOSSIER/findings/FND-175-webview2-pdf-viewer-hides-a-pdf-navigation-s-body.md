<!-- dossier-format: 1 -->
# FND-175 · WebView2 PDF viewer hides a PDF navigation's body from GetContent

- kind: finding
- status: approved
- created: 2026-12-13T20:38:35+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T20:38:35+01:00 by reynan
- valid-from: 2026-12-13T20:38:35+01:00
- task: T-812
- topic: upstream-sync
- history: 2026-12-13T20:38:35+01:00 reynan via reynan-claude: created
- history: 2026-12-13T20:38:35+01:00 reynan via reynan-claude: approved

## Observation

On WebView2 158 (Windows), WebResourceResponseReceived + GetContent for a top-level application/pdf navigation returns only the PDF viewer's 360-byte placeholder page, not the document. DevTools Network.loadNetworkResource for the main frame (includeCredentials, cache allowed) plus IO.read returns the full document through the view's own network stack (cookies, proxy, cache). crates/zephium-engine/src/platform/windows/pdf_documents.rs uses that path since 33b9e2365.

## Evidence

Diagnostics line 'pdf: body is not a PDF bytes=360' on build 046f4cc58; probe in Chrome 158 via CDP returned 2,858,365 bytes starting %PDF-; live QA on 33b9e2365 logged 'pdf: document taken bytes=2858365'.
