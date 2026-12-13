<script lang="ts">
  // Zephium's PDF reader (T-812, T-814, T-815). It shows the PDF native holds
  // for a tab: one a web page answered with (the tab keeps its address and
  // history) or one opened from this computer. The bytes are read from the
  // host in bounded chunks and drawn by pdf.js in its own worker: no PDF
  // scripts run, no forms are filled, and nothing is fetched for the PDF.
  //
  // The reader keeps one frame whatever it does (DEC-022): the toolbar's
  // controls all have fixed places, the page list and find box float over
  // the pages, and each page's box has its final size before it is drawn.
  import ArrowDown01Icon from "@hugeicons/core-free-icons/ArrowDown01Icon";
  import ArrowHorizontalIcon from "@hugeicons/core-free-icons/ArrowHorizontalIcon";
  import ArrowLeft01Icon from "@hugeicons/core-free-icons/ArrowLeft01Icon";
  import ArrowRight01Icon from "@hugeicons/core-free-icons/ArrowRight01Icon";
  import ArrowUp01Icon from "@hugeicons/core-free-icons/ArrowUp01Icon";
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";
  import Download04Icon from "@hugeicons/core-free-icons/Download04Icon";
  import FloppyDiskIcon from "@hugeicons/core-free-icons/FloppyDiskIcon";
  import FolderOpenIcon from "@hugeicons/core-free-icons/FolderOpenIcon";
  import Moon02Icon from "@hugeicons/core-free-icons/Moon02Icon";
  import PrinterIcon from "@hugeicons/core-free-icons/PrinterIcon";
  import RotateClockwiseIcon from "@hugeicons/core-free-icons/RotateClockwiseIcon";
  import Search01Icon from "@hugeicons/core-free-icons/Search01Icon";
  import SidebarLeftIcon from "@hugeicons/core-free-icons/SidebarLeftIcon";
  import Sun03Icon from "@hugeicons/core-free-icons/Sun03Icon";
  import ZoomInAreaIcon from "@hugeicons/core-free-icons/ZoomInAreaIcon";
  import ZoomOutAreaIcon from "@hugeicons/core-free-icons/ZoomOutAreaIcon";
  import type { PDFDocumentLoadingTask, PDFDocumentProxy } from "pdfjs-dist";
  import { tick, untrack } from "svelte";
  import { commands, type PdfDocumentMetaView } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import IconButton from "$shared/ui/IconButton";
  import { uiCommands as ui } from "$domain/ui-commands";
  import * as notices from "$session/notice.svelte";
  import {
    getPdfPaperMode,
    pdfCanvasPaperFilter,
    togglePdfPaperMode,
    type PdfPaperMode,
  } from "../lib/paper-mode";
  import { resolveDestination } from "../lib/pdf-destinations";
  import {
    closePdfDocument,
    openLocalPdf,
    openTabPdf,
    savePdfDocument,
    savePdfDocumentAs,
  } from "../lib/pdf-host";
  import { printPdf, printScale } from "../lib/pdf-print";
  import {
    findInPage,
    matchOrdinal,
    MAX_QUERY_LENGTH,
    stepMatch,
    type MatchRef,
    type PageMatch,
    type TextPiece,
  } from "../lib/pdf-search";
  import {
    fitWidth,
    MAX_ZOOM,
    MIN_ZOOM,
    pageInView,
    pageTops,
    parsePageInput,
    rotateClockwise,
    safeExternalUrl,
    zoomIn,
    zoomOut,
    type Rotation,
  } from "../lib/pdf-view";
  import PdfOutline, { type OutlineEntry } from "./PdfOutline.svelte";
  import PdfPage, { type PdfLinkTarget } from "./PdfPage.svelte";
  import PdfThumbnail from "./PdfThumbnail.svelte";

  let {
    tab,
    serial = null,
  }: {
    /** The tab whose PDF this reader shows. */
    tab: string;
    /** The document native holds for it; a new one (a reload) reopens. */
    serial?: number | null;
  } = $props();

  type Size = { width: number; height: number };
  type Phase = "loading" | "ready" | "failed" | "gone" | "locked";

  /** Space around and between pages. */
  const GAP = 12;
  /** The widest a page opens at when it would fill a wide window. */
  const AUTO_MAX = 1.25;
  /** Paper colour is one choice for every PDF, so no address is stored. */
  const PAPER_KEY = "reader";
  const MAX_OUTLINE = 4000;
  const SEARCH_DELAY = 150;

  let meta = $state.raw<PdfDocumentMetaView | null>(null);
  let doc = $state.raw<PDFDocumentProxy | null>(null);
  let sizes = $state.raw<Size[]>([]);
  let phase = $state<Phase>("loading");
  let zoom = $state(1);
  let fit = $state<"auto" | "width" | null>("auto");
  let rotation = $state<Rotation>(0);
  let current = $state(1);
  let pageText = $state("1");
  let pageFocused = false;
  let panel = $state<"pages" | "outline" | null>(null);
  let outline = $state.raw<OutlineEntry[]>([]);
  let paper = $state<PdfPaperMode>("light");
  let pane = $state<HTMLElement | null>(null);
  let paneWidth = $state(0);
  let printing = $state(false);
  let saving = $state(false);
  let panelList = $state<HTMLElement | null>(null);

  let findOpen = $state(false);
  let query = $state("");
  let found = $state.raw<PageMatch[][]>([]);
  let at = $state.raw<MatchRef | null>(null);
  let reveal = $state(0);
  let searching = $state(false);
  let findInput = $state<HTMLInputElement | null>(null);
  /** Each page's text once read, for searching again without reading it again. */
  const texts: (TextPiece[] | undefined)[] = [];
  let searchRun = 0;
  let destroyed = false;

  let turned = $derived(
    sizes.map((size) => (rotation % 180 === 0 ? size : { width: size.height, height: size.width })),
  );
  let boxes = $derived(
    turned.map((size) => ({
      width: Math.round(size.width * zoom),
      height: Math.round(size.height * zoom),
    })),
  );
  let tops = $derived(
    pageTops(
      boxes.map((box) => box.height),
      GAP,
    ),
  );
  let widest = $derived(turned.reduce((most, size) => Math.max(most, size.width), 0));
  let counts = $derived(found.map((list) => list.length));
  let total = $derived(counts.reduce((sum, count) => sum + count, 0));
  let filter = $derived(pdfCanvasPaperFilter(paper));
  let ready = $derived(phase === "ready" && doc !== null);

  // Opens the tab's PDF; a new tab or a new document starts over.
  $effect(() => {
    const id = tab;
    void serial;
    let stopped = false;
    let task: PDFDocumentLoadingTask | null = null;
    let held: string | null = null;
    untrack(reset);
    void (async () => {
      const opened = await openTabPdf(id);
      if (!opened) {
        if (!stopped) phase = "gone";
        return;
      }
      held = opened.meta.document_id;
      if (stopped) {
        void closePdfDocument(held);
        return;
      }
      meta = opened.meta;
      paper = getPdfPaperMode(PAPER_KEY, opened.meta.private === true);
      const pdfjs = await import("pdfjs-dist");
      const { default: worker } = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
      if (stopped) return;
      pdfjs.GlobalWorkerOptions.workerSrc = worker;
      task = pdfjs.getDocument({
        data: opened.bytes,
        enableXfa: false,
        useSystemFonts: true,
        useWasm: false,
        useWorkerFetch: false,
        stopAtErrors: false,
      });
      const pdf = await task.promise;
      const read: Size[] = [];
      for (let first = 1; first <= pdf.numPages; first += 32) {
        const batch = [];
        for (let number = first; number < first + 32 && number <= pdf.numPages; number += 1)
          batch.push(
            pdf.getPage(number).then((page) => {
              const viewport = page.getViewport({ scale: 1 });
              return { width: viewport.width, height: viewport.height };
            }),
          );
        read.push(...(await Promise.all(batch)));
        if (stopped) return;
      }
      doc = pdf;
      sizes = read;
      phase = "ready";
      void pdf.getOutline().then(
        (entries) => {
          if (!stopped) outline = readOutline(entries ?? []);
        },
        () => {},
      );
    })().catch((error: unknown) => {
      if (stopped) return;
      phase =
        typeof error === "object" &&
        error !== null &&
        "name" in error &&
        error.name === "PasswordException"
          ? "locked"
          : "failed";
    });
    return () => {
      stopped = true;
      void task?.destroy();
      if (held) void closePdfDocument(held);
    };
  });

  $effect(() => () => {
    destroyed = true;
    searchRun += 1;
  });

  function reset() {
    phase = "loading";
    meta = null;
    doc = null;
    sizes = [];
    outline = [];
    texts.length = 0;
    searchRun += 1;
    found = [];
    at = null;
    searching = false;
    current = 1;
    pageText = "1";
    fit = "auto";
    rotation = 0;
  }

  type RawOutline = { title?: unknown; dest?: unknown; url?: unknown; items?: unknown };

  function readOutline(entries: readonly RawOutline[]): OutlineEntry[] {
    let left = MAX_OUTLINE;
    const read = (list: readonly RawOutline[], depth: number): OutlineEntry[] => {
      const out: OutlineEntry[] = [];
      for (const entry of list) {
        if (left <= 0 || depth > 16) break;
        left -= 1;
        out.push({
          title: typeof entry.title === "string" ? entry.title.slice(0, 300) : "",
          dest: entry.dest ?? null,
          url: safeExternalUrl(entry.url),
          items: Array.isArray(entry.items) ? read(entry.items as RawOutline[], depth + 1) : [],
        });
      }
      return out;
    };
    return read(entries, 0);
  }

  // Fitting follows the pane's width; zooming by hand stops it.
  $effect(() => {
    const mode = fit;
    const available = paneWidth;
    const width = widest;
    if (mode === null || !(available > 0) || !(width > 0)) return;
    const next = fitWidth(available, width, GAP);
    untrack(() => setZoom(mode === "auto" ? Math.min(AUTO_MAX, next) : next, mode));
  });

  /** Changes the zoom, keeping the same spot of the same page in view. */
  function setZoom(next: number, mode: "auto" | "width" | null = null) {
    fit = mode;
    if (Math.abs(next - zoom) < 0.0005) return;
    const element = pane;
    const index = Math.max(0, current - 1);
    const top = tops[index] ?? 0;
    const height = boxes[index]?.height ?? 1;
    const into = element ? (element.scrollTop - top) / height : 0;
    const across =
      element && element.scrollWidth > element.clientWidth
        ? (element.scrollLeft + element.clientWidth / 2) / element.scrollWidth
        : 0.5;
    zoom = next;
    void tick().then(() => {
      if (!pane) return;
      pane.scrollTop = (tops[index] ?? 0) + into * (boxes[index]?.height ?? 1);
      pane.scrollLeft = across * pane.scrollWidth - pane.clientWidth / 2;
    });
  }

  function scrollToPage(index: number) {
    if (!pane || index < 0 || index >= sizes.length) return;
    pane.scrollTop = Math.max(0, (tops[index] ?? 0) - GAP / 2);
    current = index + 1;
    if (!pageFocused) pageText = String(current);
  }

  function onscroll() {
    if (!pane) return;
    const page = pageInView(tops, pane.scrollTop, pane.clientHeight);
    if (page > 0 && page !== current) {
      current = page;
      if (!pageFocused) pageText = String(page);
    }
  }

  function submitPage() {
    const page = parsePageInput(pageText, sizes.length);
    if (page === null) pageText = String(current);
    else scrollToPage(page - 1);
  }

  async function follow(target: PdfLinkTarget) {
    if ("url" in target) {
      const url = safeExternalUrl(target.url);
      if (url) void commands.browserOpenUrl(url, true);
      return;
    }
    if ("page" in target) {
      scrollToPage(target.page);
      return;
    }
    if (!doc) return;
    const index = await resolveDestination(doc, target.dest);
    if (index !== null) scrollToPage(index);
  }

  function chooseOutline(entry: OutlineEntry) {
    if (entry.url) void follow({ url: entry.url });
    else if (entry.dest !== null) void follow({ dest: entry.dest });
  }

  // Ctrl and the wheel zoom the pages rather than the window.
  $effect(() => {
    const element = pane;
    if (!element) return;
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey || !ready) return;
      event.preventDefault();
      setZoom(event.deltaY < 0 ? zoomIn(zoom) : zoomOut(zoom));
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  });

  // Find (T-814).
  async function showFind() {
    if (!ready) return;
    findOpen = true;
    await tick();
    findInput?.focus();
    findInput?.select();
  }

  function hideFind() {
    findOpen = false;
    query = "";
    searchRun += 1;
    found = [];
    at = null;
    searching = false;
    pane?.focus({ preventScroll: true });
  }

  function step(forward: boolean) {
    if (!findOpen) {
      void showFind();
      return;
    }
    const next = stepMatch(counts, at, forward, current - 1);
    if (next) show(next);
  }

  function show(match: MatchRef) {
    at = match;
    reveal += 1;
    const element = pane;
    if (!element) return;
    const top = tops[match.page] ?? 0;
    const bottom = top + (boxes[match.page]?.height ?? 0);
    if (bottom < element.scrollTop || top > element.scrollTop + element.clientHeight)
      element.scrollTop = Math.max(0, top - GAP / 2);
  }

  function revealAt(page: number, offset: number) {
    if (!pane) return;
    pane.scrollTop = Math.max(0, (tops[page] ?? 0) + offset - pane.clientHeight / 3);
  }

  async function readPageText(index: number): Promise<TextPiece[]> {
    const known = texts[index];
    if (known) return known;
    if (!doc) return [];
    const page = await doc.getPage(index + 1);
    const content = await page.getTextContent();
    const items: TextPiece[] = [];
    for (const item of content.items)
      if ("str" in item) items.push({ str: item.str, hasEOL: item.hasEOL });
    texts[index] = items;
    return items;
  }

  // Searches every page once the typing settles, nearest results first
  // shown, and goes to the first match from the page in view.
  $effect(() => {
    const text = query.slice(0, MAX_QUERY_LENGTH);
    const open = findOpen;
    const pdf = doc;
    const run = ++searchRun;
    untrack(() => {
      found = [];
      at = null;
    });
    if (!open || !pdf || !text.trim()) {
      searching = false;
      return;
    }
    searching = true;
    const timer = setTimeout(() => {
      void (async () => {
        const pages = pdf.numPages;
        const start = Math.max(0, untrack(() => current) - 1);
        const results: PageMatch[][] = Array.from({ length: pages }, () => []);
        for (let offset = 0; offset < pages; offset += 1) {
          const index = (start + offset) % pages;
          let items: TextPiece[];
          try {
            items = await readPageText(index);
          } catch {
            items = [];
          }
          if (run !== searchRun || destroyed) return;
          results[index] = findInPage(items, text);
          if (results[index].length > 0 || offset % 16 === 15 || offset === pages - 1) {
            found = results.slice();
            if (at === null) {
              const first = stepMatch(
                found.map((list) => list.length),
                null,
                true,
                start,
              );
              if (first) show(first);
            }
          }
        }
        if (run === searchRun) searching = false;
      })();
    }, SEARCH_DELAY);
    return () => clearTimeout(timer);
  });

  function findKey(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      hideFind();
    } else if (event.key === "Enter") {
      event.preventDefault();
      step(!event.shiftKey);
    }
  }

  // Print, save and open.
  async function print() {
    const pdf = doc;
    if (!pdf || printing) return;
    printing = true;
    const canvas = document.createElement("canvas");
    try {
      const shown = await printPdf(
        document,
        pdf.numPages,
        async (index) => {
          const page = await pdf.getPage(index + 1);
          const base = page.getViewport({ scale: 1 });
          const viewport = page.getViewport({ scale: printScale(base.width, base.height) });
          canvas.width = Math.max(1, Math.floor(viewport.width));
          canvas.height = Math.max(1, Math.floor(viewport.height));
          await page.render({ canvas, viewport, background: "white", intent: "print" }).promise;
          const picture = canvas.toDataURL("image/jpeg", 0.92);
          page.cleanup();
          return picture;
        },
        () => destroyed,
      );
      if (!shown && !destroyed) notices.show(m.pdf_print_failed(), "data");
    } finally {
      canvas.width = 0;
      canvas.height = 0;
      printing = false;
    }
  }

  async function save(ask: boolean) {
    const id = meta?.document_id;
    if (!id || saving) return;
    saving = true;
    try {
      const saved = ask ? await savePdfDocumentAs(id) : await savePdfDocument(id);
      if (saved) notices.show(m.pdf_saved(), "download");
    } catch {
      notices.show(m.pdf_save_failed(), "download");
    } finally {
      saving = false;
    }
  }

  async function openFile() {
    try {
      await openLocalPdf();
    } catch {
      notices.show(m.pdf_open_failed(), "data");
    }
  }

  function togglePaper() {
    paper = togglePdfPaperMode(PAPER_KEY, meta?.private === true);
  }

  function rotate() {
    const index = Math.max(0, current - 1);
    rotation = rotateClockwise(rotation);
    void tick().then(() => scrollToPage(index));
  }

  // Keys and menu items native routes here while the reader is in front.
  let handled = untrack(() => ui.uiCommand().seq);
  $effect(() => {
    const command = ui.uiCommand();
    if (command.seq === handled) return;
    handled = command.seq;
    untrack(() => {
      if (command.id === "find.show") void showFind();
      else if (command.id === "find.next") step(true);
      else if (command.id === "find.previous") step(false);
      else if (command.id === "pdf.print") void print();
      else if (command.id === "pdf.save") void save(false);
      else if (command.id === "pdf.zoomIn") setZoom(zoomIn(zoom));
      else if (command.id === "pdf.zoomOut") setZoom(zoomOut(zoom));
      else if (command.id === "pdf.zoomReset") setZoom(1);
    });
  });

  let ordinal = $derived(at ? matchOrdinal(counts, at) : 0);
  let findStatus = $derived(
    !query.trim()
      ? ""
      : total > 0
        ? m.pdf_find_count({ current: ordinal, total })
        : searching
          ? ""
          : m.pdf_find_none(),
  );
</script>

<section class="reader" aria-label={meta?.filename ?? m.pdf_viewer_title()}>
  <div class="toolbar" role="toolbar" aria-label={m.pdf_toolbar()}>
    <div class="group start">
      <IconButton
        icon={SidebarLeftIcon}
        label={m.pdf_panel_toggle()}
        active={panel !== null}
        expanded={panel !== null}
        controls="pdf-panel"
        disabled={!ready}
        onclick={() => (panel = panel === null ? "pages" : null)}
      />
      <span class="title" title={meta?.filename}>{meta?.filename ?? m.pdf_viewer_title()}</span>
    </div>
    <div class="group middle">
      <IconButton
        icon={ArrowUp01Icon}
        label={m.pdf_page_previous()}
        disabled={!ready || current <= 1}
        onclick={() => scrollToPage(current - 2)}
      />
      <input
        class="page-input"
        type="text"
        inputmode="numeric"
        aria-label={m.pdf_page_number()}
        disabled={!ready}
        bind:value={pageText}
        onfocus={(event) => {
          pageFocused = true;
          event.currentTarget.select();
        }}
        onblur={() => {
          pageFocused = false;
          pageText = String(current);
        }}
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            submitPage();
            event.currentTarget.select();
          } else if (event.key === "Escape") {
            pageText = String(current);
            pane?.focus({ preventScroll: true });
          }
        }}
      />
      <span class="count">{m.pdf_page_total({ total: sizes.length })}</span>
      <IconButton
        icon={ArrowDown01Icon}
        label={m.pdf_page_next()}
        disabled={!ready || current >= sizes.length}
        onclick={() => scrollToPage(current)}
      />
      <span class="divider" aria-hidden="true"></span>
      <IconButton
        icon={ZoomOutAreaIcon}
        label={m.pdf_zoom_out()}
        disabled={!ready || zoom <= MIN_ZOOM}
        onclick={() => setZoom(zoomOut(zoom))}
      />
      <button
        type="button"
        class="zoom"
        aria-label={m.pdf_zoom_reset()}
        title={m.pdf_zoom_reset()}
        disabled={!ready}
        onclick={() => setZoom(1)}>{Math.round(zoom * 100)}%</button
      >
      <IconButton
        icon={ZoomInAreaIcon}
        label={m.pdf_zoom_in()}
        disabled={!ready || zoom >= MAX_ZOOM}
        onclick={() => setZoom(zoomIn(zoom))}
      />
      <IconButton
        icon={ArrowHorizontalIcon}
        label={m.pdf_fit_width()}
        active={fit === "width"}
        disabled={!ready}
        onclick={() => (fit = "width")}
      />
      <IconButton
        icon={RotateClockwiseIcon}
        label={m.pdf_rotate()}
        disabled={!ready}
        onclick={rotate}
      />
    </div>
    <div class="group end">
      <IconButton
        icon={paper === "dark" ? Sun03Icon : Moon02Icon}
        label={paper === "dark" ? m.pdf_paper_light() : m.pdf_paper_dark()}
        disabled={!ready}
        onclick={togglePaper}
      />
      <IconButton
        icon={Search01Icon}
        label={m.pdf_search_placeholder()}
        active={findOpen}
        disabled={!ready}
        onclick={() => (findOpen ? hideFind() : void showFind())}
      />
      <IconButton
        icon={PrinterIcon}
        label={m.pdf_print()}
        pending={printing}
        disabled={!ready}
        onclick={() => void print()}
      />
      <IconButton
        icon={FloppyDiskIcon}
        label={m.pdf_save()}
        pending={saving}
        disabled={!meta}
        onclick={() => void save(false)}
      />
      <IconButton
        icon={Download04Icon}
        label={m.pdf_save_as()}
        disabled={!meta || saving}
        onclick={() => void save(true)}
      />
      <IconButton icon={FolderOpenIcon} label={m.pdf_open_file()} onclick={() => void openFile()} />
    </div>
  </div>

  <div class="body">
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="pages"
      tabindex="0"
      role="document"
      aria-label={m.pdf_pages()}
      aria-busy={phase === "loading"}
      bind:this={pane}
      bind:clientWidth={paneWidth}
      {onscroll}
    >
      {#if ready && doc}
        <div class="column" style:padding={`${GAP}px`} style:gap={`${GAP}px`}>
          {#each boxes as box, index (index)}
            <PdfPage
              {doc}
              {index}
              width={box.width}
              height={box.height}
              scale={zoom}
              {rotation}
              root={pane}
              {filter}
              matches={found[index] ?? []}
              selected={at?.page === index ? at.index : null}
              {reveal}
              onlink={(target) => void follow(target)}
              onreveal={(top) => revealAt(index, top)}
            />
          {/each}
        </div>
      {:else}
        <p class="state" role={phase === "loading" ? "status" : "alert"}>
          {phase === "loading"
            ? m.pdf_loading()
            : phase === "gone"
              ? m.pdf_gone()
              : phase === "locked"
                ? m.pdf_locked()
                : m.pdf_failed()}
        </p>
      {/if}
    </div>

    {#if panel !== null && ready && doc}
      <aside class="panel" id="pdf-panel" aria-label={m.pdf_panel_toggle()}>
        <div class="tabs" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={panel === "pages"}
            onclick={() => (panel = "pages")}>{m.pdf_thumbnails()}</button
          >
          <button
            type="button"
            role="tab"
            aria-selected={panel === "outline"}
            onclick={() => (panel = "outline")}>{m.pdf_bookmarks()}</button
          >
        </div>
        <div class="list" bind:this={panelList}>
          {#if panel === "pages"}
            {#each turned as size, index (index)}
              <PdfThumbnail
                {doc}
                {index}
                aspect={size.height / Math.max(1, size.width)}
                {rotation}
                current={current === index + 1}
                root={panelList}
                {filter}
                onselect={scrollToPage}
              />
            {/each}
          {:else}
            <PdfOutline entries={outline} onselect={chooseOutline} />
          {/if}
        </div>
      </aside>
    {/if}

    {#if findOpen}
      <div class="find" role="search">
        <input
          bind:this={findInput}
          bind:value={query}
          type="search"
          maxlength={MAX_QUERY_LENGTH}
          placeholder={m.pdf_search_placeholder()}
          aria-label={m.pdf_search_placeholder()}
          onkeydown={findKey}
        />
        <span class="find-count" role="status" aria-live="polite">{findStatus}</span>
        <IconButton
          icon={ArrowLeft01Icon}
          label={m.pdf_find_previous()}
          disabled={total === 0}
          onclick={() => step(false)}
        />
        <IconButton
          icon={ArrowRight01Icon}
          label={m.pdf_find_next()}
          disabled={total === 0}
          onclick={() => step(true)}
        />
        <IconButton icon={Cancel01Icon} label={m.pdf_find_close()} onclick={hideFind} />
      </div>
    {/if}
  </div>
</section>

<style>
  .reader {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    block-size: 100%;
    min-block-size: 0;
    background: var(--color-page);
    color: var(--color-text);
  }

  .toolbar {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 8px;
    block-size: 44px;
    padding-inline: 8px;
    border-block-end: 1px solid var(--color-border);
    background: var(--color-surface);
  }

  .group {
    display: flex;
    align-items: center;
    gap: 2px;
    min-inline-size: 0;
  }

  .end {
    justify-content: end;
  }

  .title {
    overflow: hidden;
    padding-inline: 6px;
    font-size: var(--text-label);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .page-input {
    inline-size: 48px;
    block-size: 26px;
    padding-inline: 6px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .page-input:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -1px;
  }

  .count {
    min-inline-size: 56px;
    padding-inline: 4px;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .divider {
    inline-size: 1px;
    block-size: 18px;
    margin-inline: 6px;
    background: var(--color-border);
  }

  .zoom {
    inline-size: 52px;
    block-size: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .zoom:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .zoom:disabled {
    color: var(--color-faint);
    cursor: default;
  }

  .zoom:hover:not(:disabled) {
    background: var(--color-fill-hover);
  }

  .body {
    position: relative;
    min-block-size: 0;
  }

  .pages {
    position: absolute;
    inset: 0;
    overflow: auto;
    background: var(--color-canvas);
    scrollbar-gutter: stable;
  }

  .pages:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .column {
    display: flex;
    flex-direction: column;
    align-items: center;
    box-sizing: border-box;
    min-inline-size: max-content;
  }

  .state {
    display: grid;
    place-items: center;
    block-size: 100%;
    margin: 0;
    padding: 24px;
    color: var(--color-muted);
    font-size: var(--text-body);
    text-align: center;
  }

  /* The page list floats over the pages' left edge, so opening it moves no
     page (DEC-022); it is opaque, being read (DEC-065). */
  .panel {
    position: absolute;
    z-index: 3;
    inset-block: 0;
    inset-inline-start: 0;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    inline-size: 184px;
    border-inline-end: 1px solid var(--color-border);
    background: var(--color-surface);
  }

  .tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px;
    padding: 6px;
    border-block-end: 1px solid var(--color-border);
  }

  .tabs button {
    padding: 4px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-caption);
    cursor: pointer;
  }

  .tabs button[aria-selected="true"] {
    background: var(--color-fill-active);
    color: var(--color-text);
  }

  .tabs button:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .list {
    overflow: auto;
    padding: 6px;
  }

  /* The find box floats at the top corner over the pages. */
  .find {
    position: absolute;
    z-index: 4;
    inset-block-start: 8px;
    inset-inline-end: 20px;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-panel);
    background: var(--color-raised);
    box-shadow: var(--shadow-popover);
  }

  .find input {
    inline-size: 200px;
    block-size: 26px;
    padding-inline: 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
  }

  .find input:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -1px;
  }

  .find-count {
    min-inline-size: 76px;
    padding-inline: 6px;
    color: var(--color-muted);
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
    text-align: center;
    white-space: nowrap;
  }

  /* Printing (lib/pdf-print.ts): only the pictures of the pages reach paper,
     one to a sheet. */
  :global([data-pdf-print]) {
    display: none;
  }

  @media print {
    :global(html[data-pdf-printing] body > :not([data-pdf-print])) {
      display: none;
    }

    :global(html[data-pdf-printing]),
    :global(html[data-pdf-printing] body) {
      overflow: visible;
      block-size: auto;
      color-scheme: light;
      background: white;
    }

    :global(html[data-pdf-printing] [data-pdf-print]) {
      display: block;
    }

    :global([data-pdf-print] img) {
      display: block;
      inline-size: 100vw;
      block-size: 100vh;
      object-fit: contain;
      break-after: page;
      break-inside: avoid;
    }

    :global([data-pdf-print] img:last-child) {
      break-after: auto;
    }
  }
</style>
