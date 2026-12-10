<script lang="ts">
  // A read-only view of PDF bytes held in memory (a mail attachment): one page
  // at a time, no saving, no editing. pdf.js runs in its own worker, loaded
  // from the app's origin (CSP `worker-src 'self'`).
  import ArrowLeft01Icon from "@hugeicons/core-free-icons/ArrowLeft01Icon";
  import ArrowRight01Icon from "@hugeicons/core-free-icons/ArrowRight01Icon";
  import IconButton from "$shared/ui/IconButton";
  import * as m from "$shared/i18n/messages";
  import type { PDFDocumentProxy } from "pdfjs-dist";

  let { bytes, name }: { bytes: Uint8Array; name: string } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  let pdf = $state.raw<PDFDocumentProxy | null>(null);
  let page = $state(1);
  let failed = $state(false);

  $effect(() => {
    const data = bytes.slice();
    let stopped = false;
    let loading: { destroy(): Promise<void> } | null = null;
    failed = false;
    page = 1;
    void (async () => {
      try {
        const pdfjs = await import("pdfjs-dist");
        const { default: worker } = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
        if (stopped) return;
        pdfjs.GlobalWorkerOptions.workerSrc = worker;
        const task = pdfjs.getDocument({ data });
        loading = task;
        const opened = await task.promise;
        if (!stopped) pdf = opened;
      } catch {
        if (!stopped) failed = true;
      }
    })();
    return () => {
      stopped = true;
      pdf = null;
      void loading?.destroy();
    };
  });

  $effect(() => {
    const doc = pdf;
    const target = canvas;
    const number = page;
    if (!doc || !target) return;
    let task: { cancel(): void; promise: Promise<void> } | null = null;
    let stopped = false;
    void (async () => {
      try {
        const shown = await doc.getPage(number);
        if (stopped) return;
        const viewport = shown.getViewport({ scale: 1.25 });
        target.width = Math.max(1, Math.floor(viewport.width));
        target.height = Math.max(1, Math.floor(viewport.height));
        task = shown.render({ canvas: target, viewport });
        await task.promise;
      } catch {
        if (!stopped) failed = true;
      }
    })();
    return () => {
      stopped = true;
      task?.cancel();
    };
  });
</script>

<figure class="pdf" aria-label={name}>
  {#if failed}
    <p class="note" role="alert">{m.mail_preview_failed()}</p>
  {:else if !pdf}
    <p class="note" role="status">{m.mail_loading()}</p>
  {/if}
  <canvas bind:this={canvas} hidden={!pdf || failed}></canvas>
  {#if pdf && !failed}
    <figcaption>
      <IconButton
        icon={ArrowLeft01Icon}
        label={m.mail_preview_previous_page()}
        disabled={page <= 1}
        onclick={() => (page -= 1)}
      />
      <span role="status">{m.mail_preview_page({ page, count: pdf.numPages })}</span>
      <IconButton
        icon={ArrowRight01Icon}
        label={m.mail_preview_next_page()}
        disabled={page >= pdf.numPages}
        onclick={() => (page += 1)}
      />
    </figcaption>
  {/if}
</figure>

<style>
  .pdf {
    display: grid;
    justify-items: center;
    gap: 6px;
    margin: 0;
  }

  canvas {
    max-inline-size: 100%;
    block-size: auto;
    border: 1px solid var(--color-border);
  }

  figcaption {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
  }
</style>
