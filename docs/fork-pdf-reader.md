# Zephium PDF reader

Owner: fork `reynanTandoyo/Zephium` (`T-257`, `T-812`, `T-814`, `T-815`).

PDFs open in Zephium's own reader in the privileged frame instead of
WebView2's Edge PDF viewer. The reader is local-only: no PDF script runs, no
form is submitted and nothing is fetched on the PDF's behalf.

## Two ways in

1. **A web page that answers with a PDF (`T-812`, Windows).** The tab stays a
   web tab: its address, history, back/forward and reload are the page's own.
   The reader covers the page the way a navigation failure does.
2. **A PDF on this computer (`T-815`).** File > Open PDF… (the macOS File
   menu and the Windows "…" menu), the reader's Open button, and Ctrl+O in a
   window with no mini window to fold back open the system file dialog; the
   chosen file opens in a new browser-owned reader tab. `file://` navigation
   stays refused.

## Data flow

```
WebView2 WebResourceResponseReceived (top-level document only)
  -> engine: crates/zephium-engine/src/platform/windows/pdf_documents.rs
       status 200/203, Content-Type application/pdf or application/x-pdf,
       Content-Length within the cap, GetContent read in bounded chunks,
       %PDF- signature, navigation epoch unchanged
  -> EngineEvent::PdfDocument { id, url, bytes: PdfBytes }
  -> app: crates/zephium-app/src/shell/pdf_documents.rs
       URL allowed, tab is a web tab with a view, committed URL is the same
       document (fragment ignored) -> TabState.pdf = PdfCover { url, serial }
       (bytes that arrive before the commit wait for it)
  -> TabView.pdf = serial; the native view leaves the layout
  -> frame Shell shows PdfViewer in the content pane
  -> desktop pdf_tab_document(tab) asks the shell (Command::PdfDocument),
     registers the bytes in desktop/src/pdf.rs, the reader reads them with
     pdf_read_chunk and closes them with pdf_close when it goes.
```

- **Caps.** 128 MiB per PDF (`zephium_core::pdf::MAX_PDF_BYTES`), checked
  against Content-Length before reading and while reading. The shell holds at
  most 16 documents and 512 MiB; the oldest reader tab falls back to its page
  when either is passed. At most 4 PDFs wait for their commit.
- **Lifetime.** Bytes live in memory only, keyed by tab. A navigation to
  another document, a reload with new bytes, a discarded or crashed view, the
  tab's closing and profile deletion all drop them. Nothing about a PDF is
  persisted; local reader tabs are never saved in the session. For a private
  window the save location is not remembered and the paper choice is kept in
  memory only.
- **Not handled (stay with the Edge viewer).** WebView2's `GetContent`
  returns nothing for bodies over about 123 MB and for responses it treats as
  downloads, so `application/octet-stream` PDFs and very large PDFs keep the
  built-in viewer or download. Partial (206) responses are refused. macOS
  keeps WebKit's own PDF view; only the local-file path is shared.

## Commands (all `CallerPolicy::Main`)

| Command | Purpose |
| --- | --- |
| `pdf_open_file` | System open dialog, then `Command::OpenPdf` (new reader tab). |
| `pdf_tab_document(tab)` | Registers a tab's PDF; returns its id, name and size. |
| `pdf_read_chunk` | Bounded base64 chunks of a registered PDF. |
| `pdf_save(id)` / `pdf_save_as(id)` | Writes the host's own bytes (never bytes from the page) where the person picks in the system dialog; Save reuses the place picked before. No download card. |
| `pdf_close`, `pdf_extract_text` | Release; bounded untrusted text for Ask/Work. |

Reader keys go through the command registry: while a reader is in front,
`page.print`, `page.save` and `zoom.*` become the UI commands `pdf.print`,
`pdf.save`, `pdf.zoomIn`, `pdf.zoomOut`, `pdf.zoomReset`; `find.*` reach the
reader instead of the page's find.

## The reader (`frame/src/features/pdf/`)

- `PdfViewer.svelte` (lazy): pdf.js (`pdfjs-dist`, Apache-2.0) in its own
  worker; `enableXfa: false`, `useWasm: false`, `useWorkerFetch: false`, no
  scripting layer. The CSP has no `connect-src` for pdf.js, so it loads no
  CMaps or standard font data; system fonts stand in.
- Continuous scroll; only pages near the view are drawn (at device pixel
  ratio, capped at 16 M pixels) and far pages give their pixels back. Zoom
  steps, fit to width, actual size, Ctrl+wheel, page box with previous/next,
  view rotation, light/dark paper (a filter on the pictures only).
- Find (`T-814`): Ctrl+F opens a floating find box; matches are highlighted
  on pdf.js's text layer, "n of m", Enter/Shift+Enter or the buttons step,
  Escape closes.
- A floating side panel with page thumbnails and the PDF's outline.
- Links: `http`/`https` open in a new tab through `browser_open_url`; other
  schemes are dropped; in-document links and outline entries jump to pages.
- Print draws each page once at 150 dpi into still pictures that alone reach
  paper, through the native `frame_print` (the page's `window.print()` is
  locked in privileged views), like Mail's print.
- Layout follows DEC-022: fixed toolbar places, the panel and find box float
  over the pages, and page boxes have their final size before they draw.
- Marking tools (highlight, note, sign) are not offered until they can be
  placed where the person clicks; `lib/pdf-marking.ts` and `lib/pdf-tools.ts`
  (pdf-lib, MIT) stay as tested building blocks for them.
