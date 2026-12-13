<script lang="ts">
  // A small picture of one page in the reader's page list (T-812). Its box
  // keeps the page's shape before it is drawn, and it is drawn only once the
  // list scrolls near it.
  import type { PDFDocumentProxy, RenderTask } from "pdfjs-dist";
  import * as m from "$shared/i18n/messages";

  let {
    doc,
    index,
    aspect,
    rotation,
    current,
    root,
    filter = "none",
    onselect,
  }: {
    doc: PDFDocumentProxy;
    index: number;
    /** Height over width at the view's turn. */
    aspect: number;
    rotation: number;
    current: boolean;
    root: HTMLElement | null;
    filter?: string;
    onselect: (index: number) => void;
  } = $props();

  /** CSS width of a picture. */
  const WIDTH = 112;

  let button = $state<HTMLElement | null>(null);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let near = $state(false);

  $effect(() => {
    const element = button;
    if (!element || typeof IntersectionObserver === "undefined") {
      near = true;
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) if (entry.isIntersecting) near = true;
      },
      { root, rootMargin: "100% 0px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  });

  $effect(() => {
    const target = canvas;
    const turn = rotation;
    if (!near || !target) return;
    let stopped = false;
    let task: RenderTask | null = null;
    void (async () => {
      try {
        const page = await doc.getPage(index + 1);
        if (stopped) return;
        const base = page.getViewport({ scale: 1, rotation: (page.rotate + turn) % 360 });
        const ratio = Math.min(globalThis.devicePixelRatio || 1, 2);
        const viewport = page.getViewport({
          scale: (WIDTH * ratio) / base.width,
          rotation: (page.rotate + turn) % 360,
        });
        target.width = Math.max(1, Math.floor(viewport.width));
        target.height = Math.max(1, Math.floor(viewport.height));
        task = page.render({ canvas: target, viewport, background: "white" });
        await task.promise;
      } catch {
        // A page that cannot be drawn keeps its blank paper.
      }
    })();
    return () => {
      stopped = true;
      task?.cancel();
    };
  });

  $effect(() => {
    if (current) button?.scrollIntoView({ block: "nearest" });
  });
</script>

<button
  type="button"
  class="thumb"
  bind:this={button}
  aria-current={current ? "page" : undefined}
  aria-label={m.pdf_page_label({ page: index + 1 })}
  onclick={() => onselect(index)}
>
  <span class="paper" style:aspect-ratio={`1 / ${aspect}`}>
    <canvas bind:this={canvas} style:filter aria-hidden="true"></canvas>
  </span>
  <span class="number">{index + 1}</span>
</button>

<style>
  .thumb {
    display: grid;
    justify-items: center;
    gap: 4px;
    inline-size: 100%;
    padding: 6px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }

  .thumb:hover {
    background: var(--color-fill-hover);
  }

  .thumb[aria-current="page"] {
    background: var(--color-fill-active);
    color: var(--color-text);
  }

  .thumb:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .paper {
    display: block;
    inline-size: 112px;
    overflow: hidden;

    /* Paper is white whatever the theme. */
    background: white;
    box-shadow: 0 0 0 1px var(--color-border);
  }

  canvas {
    display: block;
    inline-size: 100%;
    block-size: 100%;
  }
</style>
