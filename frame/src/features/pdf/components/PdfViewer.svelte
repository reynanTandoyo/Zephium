<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import {
    getPdfPaperMode,
    pdfCanvasPaperFilter,
    togglePdfPaperMode,
    type PdfPaperMode,
  } from "../lib/paper-mode";
  import { openPdfFromDialog, savePdfDocument, savePdfDocumentAs } from "../lib/pdf-host";
  import { addHighlight, addSignatureText, addTextNote } from "../lib/pdf-marking";
  import { compressPdf, deletePdfPages, rotatePdfPage } from "../lib/pdf-tools";

  let {
    documentId = null,
    filename = "document.pdf",
    initialBytes = null,
    isPrivate = false,
  }: {
    documentId?: string | null;
    filename?: string;
    initialBytes?: Uint8Array | null;
    isPrivate?: boolean;
  } = $props();

  let activeDocId = $state<string | null>(null);
  let activeFilename = $state("document.pdf");
  let bytes = $state<Uint8Array | null>(null);
  let pageCount = $state(0);
  let currentPage = $state(1);
  let zoom = $state(1);
  let searchQuery = $state("");
  let showThumbnails = $state(false);
  let showBookmarks = $state(false);
  let paperMode = $state<PdfPaperMode>("light");
  let statusText = $state("");
  let canvasEl = $state<HTMLCanvasElement | null>(null);

  $effect(() => {
    activeDocId = documentId;
    activeFilename = filename;
    bytes = initialBytes;
    paperMode = getPdfPaperMode(documentId ?? filename, isPrivate);
  });

  async function renderCurrentPage(pdfBytes: Uint8Array, pageNum: number, scale: number) {
    if (!canvasEl) return;
    try {
      const pdfjs = await import("pdfjs-dist");
      const task = pdfjs.getDocument({
        data: pdfBytes.slice(),
        useSystemFonts: true,
      });
      const pdf = await task.promise;
      pageCount = pdf.numPages;
      const safePage = Math.max(1, Math.min(pageNum, pdf.numPages));
      currentPage = safePage;
      const page = await pdf.getPage(safePage);
      const viewport = page.getViewport({ scale });
      canvasEl.width = Math.max(1, Math.floor(viewport.width));
      canvasEl.height = Math.max(1, Math.floor(viewport.height));
      const ctx = canvasEl.getContext("2d");
      if (ctx) {
        await page.render({ canvas: canvasEl, canvasContext: ctx, viewport }).promise;
      }
      await task.destroy();
    } catch {
      statusText = "Unable to render PDF";
    }
  }

  $effect(() => {
    if (bytes && canvasEl) {
      void renderCurrentPage(bytes, currentPage, zoom);
    }
  });

  function handlePaperToggle() {
    paperMode = togglePdfPaperMode(activeDocId ?? activeFilename, isPrivate);
  }

  async function handleOpen() {
    const opened = await openPdfFromDialog();
    if (!opened) return;
    activeDocId = opened.meta.document_id;
    activeFilename = opened.meta.filename;
    bytes = opened.bytes;
    currentPage = 1;
    paperMode = getPdfPaperMode(activeDocId, isPrivate);
  }

  async function handleSave() {
    if (!bytes) return;
    if (activeDocId) {
      await savePdfDocument(activeDocId, bytes);
    } else {
      await savePdfDocumentAs(activeFilename, bytes);
    }
  }

  async function handleSaveAs() {
    if (!bytes) return;
    await savePdfDocumentAs(activeFilename, bytes);
  }

  function handlePrint() {
    window.print();
  }

  async function handleRotate() {
    if (!bytes || pageCount === 0) return;
    bytes = await rotatePdfPage(bytes, currentPage - 1, 90);
  }

  async function handleDeletePage() {
    if (!bytes || pageCount <= 1) return;
    bytes = await deletePdfPages(bytes, [currentPage - 1]);
    currentPage = Math.max(1, Math.min(currentPage, pageCount - 1));
  }

  async function handleCompress() {
    if (!bytes) return;
    bytes = await compressPdf(bytes);
  }

  async function handleQuickHighlight() {
    if (!bytes || pageCount === 0) return;
    bytes = await addHighlight(bytes, currentPage - 1, { x: 48, y: 680, width: 220, height: 18 });
  }

  async function handleQuickNote() {
    if (!bytes || pageCount === 0) return;
    bytes = await addTextNote(bytes, currentPage - 1, 48, 720, "Note");
  }

  async function handleQuickSign() {
    if (!bytes || pageCount === 0) return;
    bytes = await addSignatureText(bytes, currentPage - 1, 48, 120, "Signed");
  }
</script>

<div class="pdf-viewer" data-paper-mode={paperMode}>
  <header class="pdf-toolbar" role="toolbar" aria-label={m.pdf_viewer_title()}>
    <div class="pdf-toolbar-group">
      <Button onclick={() => void handleOpen()}>{m.pdf_open_file()}</Button>
      <Button disabled={!bytes} onclick={() => void handleSave()}>{m.pdf_save()}</Button>
      <Button disabled={!bytes} onclick={() => void handleSaveAs()}>{m.pdf_save_as()}</Button>
      <Button disabled={!bytes} onclick={handlePrint}>{m.pdf_print()}</Button>
    </div>

    <div class="pdf-toolbar-group">
      <Button onclick={() => (zoom = Math.max(0.5, Number((zoom - 0.2).toFixed(2))))}>
        {m.pdf_zoom_out()}
      </Button>
      <span class="pdf-zoom">{Math.round(zoom * 100)}%</span>
      <Button onclick={() => (zoom = Math.min(3, Number((zoom + 0.2).toFixed(2))))}>
        {m.pdf_zoom_in()}
      </Button>
      <input
        type="search"
        class="pdf-search"
        bind:value={searchQuery}
        placeholder={m.pdf_search_placeholder()}
        aria-label={m.pdf_search_placeholder()}
      />
    </div>

    <div class="pdf-toolbar-group">
      <Button onclick={() => (showThumbnails = !showThumbnails)}>{m.pdf_thumbnails()}</Button>
      <Button onclick={() => (showBookmarks = !showBookmarks)}>{m.pdf_bookmarks()}</Button>
      <Button
        aria-pressed={paperMode === "dark"}
        onclick={handlePaperToggle}
        title={m.pdf_paper_toggle()}
      >
        {paperMode === "dark" ? m.pdf_paper_dark() : m.pdf_paper_light()}
      </Button>
    </div>

    <div class="pdf-toolbar-group">
      <Button disabled={!bytes} onclick={() => void handleQuickHighlight()}>
        {m.pdf_tool_highlight()}
      </Button>
      <Button disabled={!bytes} onclick={() => void handleQuickNote()}>
        {m.pdf_tool_note()}
      </Button>
      <Button disabled={!bytes} onclick={() => void handleQuickSign()}>
        {m.pdf_tool_sign()}
      </Button>
      <Button disabled={!bytes} onclick={() => void handleRotate()}>
        {m.pdf_tool_rotate()}
      </Button>
      <Button disabled={!bytes || pageCount <= 1} onclick={() => void handleDeletePage()}>
        {m.pdf_tool_delete()}
      </Button>
      <Button disabled={!bytes} onclick={() => void handleCompress()}>
        {m.pdf_tool_compress()}
      </Button>
    </div>
  </header>

  <div class="pdf-body">
    {#if showThumbnails}
      <aside class="pdf-pane" aria-label={m.pdf_thumbnails()}>
        {#each Array.from({ length: pageCount }, (_, i) => i + 1) as num (num)}
          <button
            type="button"
            class="pdf-thumb"
            class:active={num === currentPage}
            onclick={() => (currentPage = num)}
          >
            {num}
          </button>
        {/each}
      </aside>
    {/if}

    {#if showBookmarks}
      <aside class="pdf-pane" aria-label={m.pdf_bookmarks()}>
        <p class="pdf-pane-empty">{activeFilename}</p>
      </aside>
    {/if}

    <main class="pdf-stage">
      {#if statusText}
        <p class="pdf-status" role="status">{statusText}</p>
      {/if}
      <canvas bind:this={canvasEl} class="pdf-canvas" style:filter={pdfCanvasPaperFilter(paperMode)}
      ></canvas>
    </main>
  </div>
</div>

<style>
  .pdf-viewer {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    background: var(--color-surface);
    color: var(--color-ink);
  }

  .pdf-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--color-border);
  }

  .pdf-toolbar-group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .pdf-zoom {
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
    color: var(--color-muted);
  }

  .pdf-search {
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-surface-raised);
    color: var(--color-ink);
    font-size: var(--text-body);
  }

  .pdf-body {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .pdf-pane {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 140px;
    padding: 8px;
    border-right: 1px solid var(--color-border);
    overflow-y: auto;
  }

  .pdf-pane-empty {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-caption);
  }

  .pdf-thumb {
    padding: 6px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-ink);
    cursor: pointer;
  }

  .pdf-thumb.active {
    background: var(--color-surface-raised);
  }

  .pdf-stage {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    overflow: auto;
    padding: 16px;
  }

  .pdf-status {
    margin: 0 0 8px;
    color: var(--color-muted);
    font-size: var(--text-caption);
  }

  .pdf-canvas {
    max-width: 100%;
    border-radius: var(--radius-control);
  }
</style>
