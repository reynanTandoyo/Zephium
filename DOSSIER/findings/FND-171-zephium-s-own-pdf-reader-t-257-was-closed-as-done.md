<!-- dossier-format: 1 -->
# FND-171 · Zephium's own PDF reader (T-257) was closed as done but is not connected; PDFs open in WebView2's Edge viewer

- kind: finding
- status: approved
- created: 2026-12-13T10:47:22+01:00
- author: reynan
- via: reynan-claude
- approved: 2026-12-13T10:47:22+01:00 by reynan
- valid-from: 2026-12-13T10:47:22+01:00
- task: T-812
- topic: security
- history: 2026-12-13T10:47:22+01:00 reynan via reynan-claude: created
- history: 2026-12-13T10:47:22+01:00 reynan via reynan-claude: approved

## Observation

Live check 2026-12-13 on the installed Zephium Custom (Windows 11). An https PDF (arXiv 1706.03762) opens in WebView2's Edge PDF viewer (chrome-extension://mhjf.../edge_pdf). Works: sharp rendering, page box (with Enter), zoom, fit, table of contents (jumps), internal links (jump to references), Ctrl+P print dialog with correct preview, Ctrl+S Save As, Zephium's own Find on page with focus outside the PDF (11 matches, next/previous/done). Hidden: Save, Print, Draw, Highlight buttons; settings menu only has Pin toolbar and Document properties. Broken: the viewer's Find button and Ctrl+F with the PDF focused open nothing; Ctrl+S ignores the folder picked in Save As (file lands in Downloads) and asks Allow downloads from the site first; file:/// PDFs cannot be opened (navigation allows only http/https). The own reader frame/src/features/pdf (PdfViewer, PdfTabGroup) is imported nowhere; only PdfPreview is used (Mail attachment preview, which works: Netto receipt rendered, Page 1 of 1). T-284 (route PDF navigations) carries 'forced done without verify' from agy-main on 2026-12-04; the routing does not exist. The viewer itself is a stub: its search box is not wired, Bookmarks shows only the file name, Thumbnails are numbered buttons, Highlight/Note/Sign stamp fixed coordinates, Print calls window.print on the whole app.
