# Zephium Local PDF Reader & Toolkit Design

Owner: fork `reynanTandoyo/Zephium` (`T-257`, `T-283`).

## Goal

Replace WebView2's built-in PDF viewer (which hides Save, Save As, and Print
in Zephium and offers no local tools) with a local-only PDF reader and toolkit
in Zephium's privileged frame, built exclusively on permissively licensed
libraries with zero cloud upload and zero GPL code.

## Architecture & Data Flow

1. **Navigation interception (`crates/zephium-engine`, `crates/zephium-app`):**
   - Detect PDF navigations by `Content-Type: application/pdf` (with sniffing
     for `%PDF-` magic header on octet-stream `.pdf` responses) or local
     `file://.../*.pdf` opens.
   - Instead of letting WebView2 render its built-in PDF plugin, the engine
     marks the tab's content kind as `TabContent::Pdf { document_id }` and
     hands the bounded raw PDF bytes (capped at `MAX_PDF_BYTES`, e.g. 128 MiB)
     to the Rust host (`desktop/src/pdf.rs`).
2. **Rust PDF host (`desktop/src/pdf.rs`):**
   - Stores open PDF documents in a bounded, profile-scoped in-memory map
     keyed by opaque `document_id` (freed immediately when the tab closes).
   - Exposes `CallerPolicy::Main`-only IPC commands:
     - `pdf_read_chunk(document_id, offset, len)` — bounded chunk transfer to
       the viewer so large PDFs never blow single IPC message limits.
     - `pdf_save(document_id, bytes)` / `pdf_save_as(document_id, bytes)` —
       writes via `rfd` native Save dialog (never arbitrary paths from JS).
     - `pdf_print(document_id)` — invokes native print pipeline.
     - `pdf_extract_text(document_id)` — bounded plain-text extraction for
       Work and Ask-AI (treated strictly as untrusted data).
3. **Privileged-frame viewer (`frame/src/features/pdf/`):**
   - Lazy-loaded chunk (`loadPdfViewer`) so startup bundle budgets stay
     untouched when no PDF is open.
   - Renders pages using **PDF.js** (`pdfjs-dist`, **Apache-2.0**) with a
     dedicated Web Worker, `isEvalSupported: false`, `enableScripting: false`
     (PDF embedded JavaScript is **never** executed), and external links
     routed through `commands.browserOpenUrl(url, true)` after scheme
     validation (`http:` / `https:` only).

## Security Model (`docs/security-model.md`)

- **Untrusted PDF input:** Malicious PDFs can attempt JavaScript execution,
  form-submit exfiltration, file-URI traversal, or decompression bombs.
  - PDF embedded JS is disabled (`enableScripting: false`).
  - Form actions / external network fetches from inside a PDF are blocked by
    the app CSP and PDF.js config.
  - Byte size, page count, and extraction lengths are strictly bounded in Rust
    and in the worker.
  - The PDF.js worker has no access to Tauri/Wry IPC; only the privileged
    Svelte shell invokes the closed `pdf_*` commands.
- **Private windows:** Per-PDF paper preferences and recent PDF metadata are
  never persisted for private/incognito tabs.

## Libraries & Licences (local-only, no GPL)

| Capability | Library | Licence |
| --- | --- | --- |
| PDF parsing, rendering, text search, thumbnails, outline | `pdfjs-dist` | Apache-2.0 |
| Highlight, draw, text notes, form fill, sign, merge, split, reorder, rotate, delete | `pdf-lib` | MIT |
| Compression & password protect/unlock | `qpdf` / Rust `lopdf` (already in workspace!) | Apache-2.0 / MIT |

Note: `lopdf` is **already** in `Cargo.lock` (used in workspace), making
Rust-side inspection/compression/encryption possible without introducing GPL
dependencies.

## Phased Delivery Plan

1. **Phase 1 — Reading (`T-284`, `T-285`):** Rust interception & `desktop/src/pdf.rs`
   IPC + lazy PDF.js viewer (render, zoom, search, thumbnails, bookmarks,
   Save / Save As / Print).
2. **Phase 2 — Zephium UX extras (`T-286`, `T-287`):**
   - **Per-PDF light/dark paper toggle** (`light`: white paper / black text;
     `dark`: black paper / white text), scoped strictly to the PDF canvas and
     remembered per PDF identity (never mutating browser theme).
   - **Collapsible PDF tab group** in the sidebar and compact rail, following
     `DEC-022` (no layout jumps when opening/closing/collapsing PDFs).
3. **Phase 3 — Local marking (`T-288`):** Highlight, freehand draw, text notes,
   AcroForm fill, drawn/typed signature, saved locally via `pdf-lib`.
4. **Phase 4 — Page tools & AI (`T-289`, `T-290`):** Merge, split, reorder,
   rotate, delete, compress, extract images, PDF-to-image, protect/unlock,
   plus bounded Work / Ask-AI text access.
