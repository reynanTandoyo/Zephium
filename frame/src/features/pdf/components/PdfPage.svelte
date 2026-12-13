<script lang="ts">
  // One page of the reader (T-812). Its box always has the page's size at the
  // current zoom, drawn or not, so the column never moves while pages draw.
  // Only pages near the view are drawn; one scrolled far away gives its
  // pixels back. Over the picture lie the page's text (to select and to find
  // in) and its links.
  import type { PDFDocumentProxy, PDFPageProxy, RenderTask, TextLayer } from "pdfjs-dist";
  import * as m from "$shared/i18n/messages";
  import type { PageMatch } from "../lib/pdf-search";
  import { safeExternalUrl } from "../lib/pdf-view";

  /** Where a link on the page leads: a page of this PDF (0-based) or a web
   *  address. */
  export type PdfLinkTarget = { dest: unknown } | { page: number } | { url: string };

  type Link = { left: number; top: number; width: number; height: number; target: PdfLinkTarget };
  type Box = { left: number; top: number; width: number; height: number };

  let {
    doc,
    index,
    width,
    height,
    scale,
    rotation,
    root,
    filter = "none",
    matches = [],
    selected = null,
    reveal = 0,
    onlink,
    onreveal,
  }: {
    doc: PDFDocumentProxy;
    /** 0-based. */
    index: number;
    /** The box's size in CSS pixels at this zoom and turn. */
    width: number;
    height: number;
    scale: number;
    /** The view's own turn, added to the page's. */
    rotation: number;
    /** The scrolling column, for knowing when the page is near. */
    root: HTMLElement | null;
    filter?: string;
    matches?: readonly PageMatch[];
    /** The match the find box is on, when it is on this page. */
    selected?: number | null;
    /** Changes when the selected match should be brought into view. */
    reveal?: number;
    onlink: (target: PdfLinkTarget) => void;
    /** Asks the column to show the selected match, `top` pixels into the page. */
    onreveal: (top: number) => void;
  } = $props();

  /** Most pixels one page's picture may take. */
  const MAX_PIXELS = 16_777_216;

  let box = $state<HTMLElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let textBox = $state<HTMLElement | null>(null);
  let near = $state(false);
  let drawn = $state(false);
  let failed = $state(false);
  let links = $state.raw<Link[]>([]);
  let textDivs = $state.raw<HTMLElement[]>([]);
  let highlights = $state.raw<(Box & { selected: boolean })[]>([]);
  let revealed = 0;

  $effect(() => {
    const element = box;
    if (!element || typeof IntersectionObserver === "undefined") {
      near = true;
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) near = entry.isIntersecting;
      },
      { root, rootMargin: "150% 0px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  });

  // Draws the page while it is near, again whenever zoom or turn changes,
  // and lets go of everything once it is far.
  $effect(() => {
    const target = canvas;
    const text = textBox;
    const show = near;
    const zoom = scale;
    const turn = rotation;
    if (!target || !text) return;
    if (!show) {
      release(target, text);
      return;
    }
    let stopped = false;
    let task: RenderTask | null = null;
    let layer: TextLayer | null = null;
    let page: PDFPageProxy | null = null;
    failed = false;
    void (async () => {
      try {
        const [pdfjs, loaded] = await Promise.all([import("pdfjs-dist"), doc.getPage(index + 1)]);
        page = loaded;
        if (stopped) return;
        const viewport = loaded.getViewport({
          scale: zoom,
          rotation: (loaded.rotate + turn) % 360,
        });
        const ratio = Math.min(
          globalThis.devicePixelRatio || 1,
          Math.sqrt(MAX_PIXELS / Math.max(1, viewport.width * viewport.height)),
        );
        const drawing = document.createElement("canvas");
        drawing.width = Math.max(1, Math.floor(viewport.width * ratio));
        drawing.height = Math.max(1, Math.floor(viewport.height * ratio));
        task = loaded.render({
          canvas: drawing,
          viewport,
          transform: ratio === 1 ? undefined : [ratio, 0, 0, ratio, 0, 0],
          background: "white",
        });
        await task.promise;
        if (stopped) return;
        // The finished picture replaces the old one at once, so a page being
        // drawn again at a new zoom never flashes empty.
        target.width = drawing.width;
        target.height = drawing.height;
        target.getContext("2d")?.drawImage(drawing, 0, 0);
        drawing.width = 0;
        drawing.height = 0;
        drawn = true;

        const content = await loaded.getTextContent();
        if (stopped) return;
        text.replaceChildren();
        text.style.setProperty("--scale-factor", String(viewport.scale));
        text.style.setProperty("--user-unit", String(viewport.userUnit ?? 1));
        layer = new pdfjs.TextLayer({ textContentSource: content, container: text, viewport });
        await layer.render();
        if (stopped) return;
        textDivs = layer.textDivs;

        const annotations = await loaded.getAnnotations({ intent: "display" });
        if (stopped) return;
        links = pageLinks(annotations, viewport);
      } catch {
        if (!stopped) failed = !drawn;
      }
    })();
    return () => {
      stopped = true;
      task?.cancel();
      layer?.cancel();
      page?.cleanup();
    };
  });

  function release(target: HTMLCanvasElement, text: HTMLElement) {
    target.width = 0;
    target.height = 0;
    text.replaceChildren();
    drawn = false;
    textDivs = [];
    links = [];
    highlights = [];
  }

  type Annotation = {
    subtype?: unknown;
    rect?: unknown;
    url?: unknown;
    dest?: unknown;
    action?: unknown;
  };

  const NAMED: Record<string, (current: number, count: number) => number> = {
    NextPage: (current, count) => Math.min(count - 1, current + 1),
    PrevPage: (current) => Math.max(0, current - 1),
    FirstPage: () => 0,
    LastPage: (_, count) => count - 1,
  };

  function pageLinks(
    annotations: readonly Annotation[],
    viewport: { convertToViewportPoint(x: number, y: number): unknown[] },
  ): Link[] {
    const found: Link[] = [];
    for (const annotation of annotations.slice(0, 2000)) {
      if (annotation.subtype !== "Link" || !Array.isArray(annotation.rect)) continue;
      let target: PdfLinkTarget | null = null;
      const url = safeExternalUrl(annotation.url);
      if (url) target = { url };
      else if (annotation.dest !== undefined && annotation.dest !== null)
        target = { dest: annotation.dest };
      else if (typeof annotation.action === "string" && annotation.action in NAMED)
        target = { page: NAMED[annotation.action]!(index, doc.numPages) };
      if (!target) continue;
      const [ax, ay, bx, by] = annotation.rect as unknown[];
      if (![ax, ay, bx, by].every((value) => typeof value === "number" && Number.isFinite(value)))
        continue;
      const [x1, y1] = viewport.convertToViewportPoint(ax as number, ay as number) as number[];
      const [x2, y2] = viewport.convertToViewportPoint(bx as number, by as number) as number[];
      if (![x1, y1, x2, y2].every((value) => Number.isFinite(value))) continue;
      found.push({
        left: Math.min(x1!, x2!),
        top: Math.min(y1!, y2!),
        width: Math.abs(x2! - x1!),
        height: Math.abs(y2! - y1!),
        target,
      });
    }
    return found;
  }

  // Marks every match on the page over its text, and brings the selected one
  // into view when asked.
  $effect(() => {
    const divs = textDivs;
    const found = matches;
    const current = selected;
    const element = box;
    // Read so a new zoom (new text) recomputes.
    void width;
    void height;
    if (!element || divs.length === 0 || found.length === 0) {
      highlights = [];
      return;
    }
    const origin = element.getBoundingClientRect();
    const boxes: (Box & { selected: boolean })[] = [];
    found.forEach((match, at) => {
      const range = document.createRange();
      try {
        const start = divs[match.start.item]?.firstChild;
        const end = divs[match.end.item]?.firstChild;
        if (!start || !end) return;
        range.setStart(start, Math.min(match.start.offset, start.textContent?.length ?? 0));
        range.setEnd(end, Math.min(match.end.offset, end.textContent?.length ?? 0));
      } catch {
        return;
      }
      for (const rect of range.getClientRects()) {
        if (rect.width === 0 || rect.height === 0) continue;
        boxes.push({
          left: rect.left - origin.left,
          top: rect.top - origin.top,
          width: rect.width,
          height: rect.height,
          selected: at === current,
        });
      }
    });
    highlights = boxes;
    const chosen = boxes.find((spot) => spot.selected);
    if (chosen && reveal !== revealed) {
      revealed = reveal;
      onreveal(chosen.top);
    }
  });
</script>

<div
  class="pdf-page"
  role="group"
  aria-label={m.pdf_page_label({ page: index + 1 })}
  data-page={index + 1}
  bind:this={box}
  style:width={`${width}px`}
  style:height={`${height}px`}
>
  <canvas bind:this={canvas} style:filter aria-hidden="true"></canvas>
  <div class="text-layer" bind:this={textBox}></div>
  {#if highlights.length > 0}<div class="marks" aria-hidden="true">
      {#each highlights as spot, at (at)}<span
          class="mark"
          class:selected={spot.selected}
          style:left={`${spot.left}px`}
          style:top={`${spot.top}px`}
          style:width={`${spot.width}px`}
          style:height={`${spot.height}px`}
        ></span>{/each}
    </div>{/if}
  {#each links as link, at (at)}<button
      type="button"
      class="link"
      aria-label={"url" in link.target ? link.target.url : m.pdf_link_in_document()}
      style:left={`${link.left}px`}
      style:top={`${link.top}px`}
      style:width={`${link.width}px`}
      style:height={`${link.height}px`}
      onclick={() => onlink(link.target)}
    ></button>{/each}
  {#if failed}<p class="failed" role="alert">{m.pdf_page_failed()}</p>{/if}
</div>

<style>
  .pdf-page {
    position: relative;
    flex: none;
    overflow: hidden;

    /* Paper is white whatever the theme; dark paper is a filter on the picture. */
    background: white;
    box-shadow: 0 0 0 1px var(--color-border);
  }

  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .marks {
    position: absolute;
    inset: 0;
    z-index: 1;
    pointer-events: none;
  }

  /* Find marks sit on the paper, not on the theme, so they use fixed
     highlighter colours that read on light and dark paper alike; they stay
     see-through so the words under them stay legible. */
  .mark {
    position: absolute;
    border-radius: 2px;
    background: rgb(255 214 0 / 55%);
  }

  .mark.selected {
    background: rgb(255 140 0 / 65%);
    outline: 2px solid rgb(214 90 0);
  }

  .link {
    position: absolute;
    z-index: 2;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }

  .link:hover {
    background: color-mix(in srgb, var(--color-accent) 12%, transparent);
  }

  .link:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 1px;
  }

  .failed {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    margin: 0;
    color: dimgray;
    font-size: var(--text-label);
  }

  /* pdf.js lays the page's text out over the picture; these are its own
     rules for that layer (pdfjs-dist/web/pdf_viewer.css, .textLayer). */
  .text-layer {
    --total-scale-factor: calc(var(--scale-factor) * var(--user-unit));
    --scale-round-x: 1px;
    --scale-round-y: 1px;
    --min-font-size: 1;
    --text-scale-factor: calc(var(--total-scale-factor) * var(--min-font-size));
    --min-font-size-inv: calc(1 / var(--min-font-size));

    color-scheme: only light;
    position: absolute;
    z-index: 0;
    inset: 0;
    overflow: clip;
    opacity: 1;
    line-height: 1;
    letter-spacing: normal;
    word-spacing: normal;
    text-align: initial;
    text-size-adjust: none;
    forced-color-adjust: none;
    transform-origin: 0 0;
    caret-color: CanvasText;
  }

  .text-layer:global([data-main-rotation="90"]) {
    transform: rotate(90deg) translateY(-100%);
  }

  .text-layer:global([data-main-rotation="180"]) {
    transform: rotate(180deg) translate(-100%, -100%);
  }

  .text-layer:global([data-main-rotation="270"]) {
    transform: rotate(270deg) translateX(-100%);
  }

  .text-layer :global(:is(span, br)) {
    position: absolute;
    color: transparent;
    white-space: pre;
    cursor: text;
    transform-origin: 0% 0%;
    user-select: text;
  }

  .text-layer > :global(:not([class~="markedContent"])),
  .text-layer :global([class~="markedContent"] span:not([class~="markedContent"])) {
    --font-height: 0;
    --scale-x: 1;
    --rotate: 0deg;

    z-index: 1;
    font-size: calc(var(--text-scale-factor) * var(--font-height));
    transform: rotate(var(--rotate)) scaleX(var(--scale-x)) scale(var(--min-font-size-inv));
  }

  .text-layer :global([class~="markedContent"]) {
    display: contents;
  }

  .text-layer :global(span[role="img"]) {
    cursor: default;
    user-select: none;
  }

  .text-layer :global(::selection) {
    background: color-mix(in srgb, AccentColor, transparent 50%);
    color: transparent;
  }

  .text-layer :global(br::selection) {
    background: transparent;
  }

  .text-layer :global([class~="endOfContent"]) {
    position: absolute;
    z-index: 0;
    display: block;
    inset: 100% 0 0;
    cursor: default;
    user-select: none;
  }
</style>
