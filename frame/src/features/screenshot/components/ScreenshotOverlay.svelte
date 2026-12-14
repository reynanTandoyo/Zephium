<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import type { ScreenshotModeView, ScreenshotSaveOutcomeView } from "$shared/ipc/bindings";
  import {
    MARKUP_COLOR_TOKENS,
    cropImageToDataUrl,
    drawShape,
    normalizeCropBox,
    renderAnnotatedCanvas,
    resolveTokenColor,
    type CropBox,
    type MarkupColorToken,
    type MarkupShape,
    type MarkupTool,
    type Point,
  } from "../lib/markup-model";
  import type { ScreenshotStore } from "../lib/screenshot-store.svelte";

  type Props = {
    store: ScreenshotStore;
    onCapture: (mode: ScreenshotModeView) => void;
    onSave: (pngDataUrl: string) => Promise<ScreenshotSaveOutcomeView>;
    onNotice?: (message: string) => void;
  };

  let { store, onCapture, onSave, onNotice }: Props = $props();

  let overlayEl = $state<HTMLDivElement | null>(null);
  let regionImgEl = $state<HTMLImageElement | null>(null);
  let editorImgEl = $state<HTMLImageElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);

  let activeTool = $state<MarkupTool>("arrow");
  let activeColor = $state<MarkupColorToken>("danger");
  let shapes = $state<MarkupShape[]>([]);
  let draftShape = $state<MarkupShape | null>(null);
  let textDraft = $state<{ x: number; y: number; value: string } | null>(null);
  let saving = $state(false);
  let copying = $state(false);

  // Region selection drag state (in display CSS pixels relative to regionImgEl)
  let dragStart = $state<Point | null>(null);
  let dragCurrent = $state<Point | null>(null);

  const phase = $derived(store.phase());
  const dataUrl = $derived(store.dataUrl());

  $effect(() => {
    if (phase !== "editor") {
      shapes = [];
      draftShape = null;
      textDraft = null;
    }
    if (phase !== "region") {
      dragStart = null;
      dragCurrent = null;
    }
  });

  function resolveColor(token: MarkupColorToken): string {
    return resolveTokenColor(token, overlayEl);
  }

  function redrawCanvas() {
    if (!canvasEl || !editorImgEl) return;
    const w = editorImgEl.naturalWidth || editorImgEl.width;
    const h = editorImgEl.naturalHeight || editorImgEl.height;
    if (w <= 0 || h <= 0) return;
    if (canvasEl.width !== w || canvasEl.height !== h) {
      canvasEl.width = w;
      canvasEl.height = h;
    }
    const ctx = canvasEl.getContext("2d");
    if (!ctx) return;
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(editorImgEl, 0, 0, w, h);
    for (const shape of shapes) {
      drawShape(ctx, shape, resolveColor);
    }
    if (draftShape) {
      drawShape(ctx, draftShape, resolveColor);
    }
  }

  $effect(() => {
    void shapes;
    void draftShape;
    void dataUrl;
    if (phase === "editor") {
      redrawCanvas();
    }
  });

  function handleKeydown(event: KeyboardEvent) {
    if (phase === "idle") return;
    if (event.key === "Escape") {
      event.preventDefault();
      if (textDraft) {
        textDraft = null;
      } else {
        store.close();
      }
    } else if (
      phase === "editor" &&
      (event.ctrlKey || event.metaKey) &&
      event.key.toLowerCase() === "z" &&
      !textDraft
    ) {
      event.preventDefault();
      undo();
    }
  }

  function undo() {
    if (shapes.length > 0) {
      shapes = shapes.slice(0, -1);
    }
  }

  function canvasPoint(event: PointerEvent): Point | null {
    if (!canvasEl) return null;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const scaleX = canvasEl.width / rect.width;
    const scaleY = canvasEl.height / rect.height;
    return {
      x: (event.clientX - rect.left) * scaleX,
      y: (event.clientY - rect.top) * scaleY,
    };
  }

  function onCanvasPointerDown(event: PointerEvent) {
    if (event.button !== 0) return;
    const pt = canvasPoint(event);
    if (!pt) return;
    if (activeTool === "text") {
      textDraft = { x: pt.x, y: pt.y, value: "" };
      return;
    }
    canvasEl?.setPointerCapture(event.pointerId);
    if (activeTool === "arrow") {
      draftShape = { kind: "arrow", from: pt, to: pt, color: activeColor, width: 4 };
    } else if (activeTool === "rect") {
      draftShape = {
        kind: "rect",
        x: pt.x,
        y: pt.y,
        width: 0,
        height: 0,
        color: activeColor,
        strokeWidth: 4,
      };
    } else if (activeTool === "highlighter") {
      draftShape = { kind: "highlighter", points: [pt], color: activeColor, width: 18 };
    }
  }

  function onCanvasPointerMove(event: PointerEvent) {
    if (!draftShape) return;
    const pt = canvasPoint(event);
    if (!pt) return;
    if (draftShape.kind === "arrow") {
      draftShape = { ...draftShape, to: pt };
    } else if (draftShape.kind === "rect") {
      draftShape = {
        ...draftShape,
        width: pt.x - draftShape.x,
        height: pt.y - draftShape.y,
      };
    } else if (draftShape.kind === "highlighter") {
      draftShape = { ...draftShape, points: [...draftShape.points, pt] };
    }
  }

  function onCanvasPointerUp(event: PointerEvent) {
    if (!draftShape) return;
    canvasEl?.releasePointerCapture(event.pointerId);
    shapes = [...shapes, draftShape];
    draftShape = null;
  }

  function commitTextDraft() {
    if (!textDraft) return;
    const trimmed = textDraft.value.trim();
    if (trimmed) {
      shapes = [
        ...shapes,
        {
          kind: "text",
          x: textDraft.x,
          y: textDraft.y,
          text: trimmed,
          color: activeColor,
          fontSize: 22,
        },
      ];
    }
    textDraft = null;
  }

  function regionDisplayBox(): CropBox | null {
    if (!dragStart || !dragCurrent || !regionImgEl) return null;
    const rect = regionImgEl.getBoundingClientRect();
    return normalizeCropBox(dragStart, dragCurrent, rect.width, rect.height);
  }

  function onRegionPointerDown(event: PointerEvent) {
    if (event.button !== 0 || !regionImgEl) return;
    const rect = regionImgEl.getBoundingClientRect();
    dragStart = { x: event.clientX - rect.left, y: event.clientY - rect.top };
    dragCurrent = dragStart;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function onRegionPointerMove(event: PointerEvent) {
    if (!dragStart || !regionImgEl) return;
    const rect = regionImgEl.getBoundingClientRect();
    dragCurrent = { x: event.clientX - rect.left, y: event.clientY - rect.top };
  }

  function onRegionPointerUp(event: PointerEvent) {
    if (!dragStart || !dragCurrent || !regionImgEl) return;
    (event.currentTarget as HTMLElement).releasePointerCapture(event.pointerId);
    const rect = regionImgEl.getBoundingClientRect();
    const scaleX = (regionImgEl.naturalWidth || rect.width) / Math.max(1, rect.width);
    const scaleY = (regionImgEl.naturalHeight || rect.height) / Math.max(1, rect.height);
    const box = normalizeCropBox(
      { x: dragStart.x * scaleX, y: dragStart.y * scaleY },
      { x: dragCurrent.x * scaleX, y: dragCurrent.y * scaleY },
      regionImgEl.naturalWidth || rect.width,
      regionImgEl.naturalHeight || rect.height,
    );
    dragStart = null;
    dragCurrent = null;
    if (box) {
      const cropped = cropImageToDataUrl(regionImgEl, box);
      store.applyRegionCrop(cropped);
    }
  }

  async function copyToClipboard() {
    if (!editorImgEl || copying) return;
    copying = true;
    try {
      const out = renderAnnotatedCanvas(editorImgEl, shapes, resolveColor);
      const blob = await new Promise<Blob | null>((resolve) => out.toBlob(resolve, "image/png"));
      if (blob && typeof ClipboardItem !== "undefined" && navigator.clipboard?.write) {
        await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
        onNotice?.(m.screenshot_copied());
      } else {
        onNotice?.(m.screenshot_copy_failed());
      }
    } catch {
      onNotice?.(m.screenshot_copy_failed());
    } finally {
      copying = false;
    }
  }

  async function saveImage() {
    if (!editorImgEl || saving) return;
    saving = true;
    try {
      const out = renderAnnotatedCanvas(editorImgEl, shapes, resolveColor);
      const outcome = await onSave(out.toDataURL("image/png"));
      if (outcome === "saved") {
        onNotice?.(m.screenshot_saved());
        store.close();
      } else if (outcome === "failed") {
        onNotice?.(m.screenshot_save_failed());
      }
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if phase !== "idle"}
  <div
    class="screenshot-overlay"
    bind:this={overlayEl}
    role="dialog"
    aria-modal="true"
    aria-label={m.screenshot_title()}
  >
    {#if phase === "chooser"}
      <div class="chooser-card" data-testid="screenshot-chooser">
        <span class="chooser-title">{m.screenshot_title()}</span>
        <div class="chooser-actions">
          <button type="button" class="tool-btn" onclick={() => onCapture("visible")}>
            {m.screenshot_visible()}
          </button>
          <button type="button" class="tool-btn" onclick={() => onCapture("region")}>
            {m.screenshot_region()}
          </button>
          <button type="button" class="tool-btn" onclick={() => onCapture("full")}>
            {m.screenshot_full()}
          </button>
          <button type="button" class="tool-btn ghost" onclick={() => store.close()}>
            {m.screenshot_close()}
          </button>
        </div>
      </div>
    {:else if phase === "capturing"}
      <div class="status-pill" data-testid="screenshot-capturing">
        {m.screenshot_capturing()}
      </div>
    {:else if phase === "region" && dataUrl}
      <div class="editor-shell">
        <div class="toolbar">
          <span class="toolbar-hint">{m.screenshot_region_hint()}</span>
          <button type="button" class="tool-btn ghost" onclick={() => store.close()}>
            {m.screenshot_close()}
          </button>
        </div>
        <div
          class="region-stage"
          role="application"
          aria-label={m.screenshot_region()}
          onpointerdown={onRegionPointerDown}
          onpointermove={onRegionPointerMove}
          onpointerup={onRegionPointerUp}
        >
          <div class="region-frame">
            <img
              bind:this={regionImgEl}
              src={dataUrl}
              alt={m.screenshot_title()}
              draggable="false"
            />
            {#if regionDisplayBox()}
              {@const box = regionDisplayBox()!}
              <div
                class="region-selection"
                style="left:{box.x}px;top:{box.y}px;width:{box.width}px;height:{box.height}px;"
              >
                <span class="region-badge">{box.width} × {box.height}</span>
              </div>
            {/if}
          </div>
        </div>
      </div>
    {:else if phase === "editor" && dataUrl}
      <div class="editor-shell" data-testid="screenshot-editor">
        <div class="toolbar">
          <div class="toolbar-group" role="group" aria-label={m.screenshot_tools()}>
            <button
              type="button"
              class="tool-btn"
              aria-pressed={activeTool === "arrow"}
              onclick={() => (activeTool = "arrow")}
            >
              {m.screenshot_tool_arrow()}
            </button>
            <button
              type="button"
              class="tool-btn"
              aria-pressed={activeTool === "rect"}
              onclick={() => (activeTool = "rect")}
            >
              {m.screenshot_tool_rect()}
            </button>
            <button
              type="button"
              class="tool-btn"
              aria-pressed={activeTool === "text"}
              onclick={() => (activeTool = "text")}
            >
              {m.screenshot_tool_text()}
            </button>
            <button
              type="button"
              class="tool-btn"
              aria-pressed={activeTool === "highlighter"}
              onclick={() => (activeTool = "highlighter")}
            >
              {m.screenshot_tool_highlighter()}
            </button>
          </div>

          <div class="toolbar-group" role="group" aria-label={m.screenshot_colors()}>
            {#each MARKUP_COLOR_TOKENS as token (token)}
              <button
                type="button"
                class="color-swatch"
                data-token={token}
                aria-label={token}
                aria-pressed={activeColor === token}
                onclick={() => (activeColor = token)}
              ></button>
            {/each}
          </div>

          <div class="toolbar-group">
            <button type="button" class="tool-btn" disabled={shapes.length === 0} onclick={undo}>
              {m.screenshot_undo()}
            </button>
            <button type="button" class="tool-btn" disabled={copying} onclick={copyToClipboard}>
              {m.screenshot_copy()}
            </button>
            <button type="button" class="tool-btn primary" disabled={saving} onclick={saveImage}>
              {m.screenshot_save()}
            </button>
            <button type="button" class="tool-btn ghost" onclick={() => store.close()}>
              {m.screenshot_close()}
            </button>
          </div>
        </div>

        <div class="canvas-stage">
          <img
            bind:this={editorImgEl}
            src={dataUrl}
            alt=""
            class="source-image"
            onload={redrawCanvas}
          />
          <canvas
            bind:this={canvasEl}
            class="markup-canvas"
            onpointerdown={onCanvasPointerDown}
            onpointermove={onCanvasPointerMove}
            onpointerup={onCanvasPointerUp}
          ></canvas>
          {#if textDraft}
            <div class="text-input-bar">
              <input
                type="text"
                bind:value={textDraft.value}
                placeholder={m.screenshot_text_placeholder()}
                onkeydown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    commitTextDraft();
                  }
                }}
                onblur={commitTextDraft}
              />
            </div>
          {/if}
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .screenshot-overlay {
    position: fixed;
    inset: 0;
    z-index: 900;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding-top: var(--caption-height, 32px);
    background: color-mix(in srgb, var(--color-surface, canvas) 82%, transparent);
    backdrop-filter: blur(6px);
  }

  .chooser-card,
  .status-pill {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px 20px;
    border-radius: var(--radius-row);
    background: var(--color-surface, canvas);
    color: var(--color-ink, canvastext);
    border: 1px solid var(--color-border, currentcolor);
    box-shadow: var(--shadow-tile);
  }

  .chooser-title {
    font-size: 14px;
    font-weight: 600;
  }

  .chooser-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .editor-shell {
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 16px;
    background: var(--color-surface, canvas);
    border-bottom: 1px solid var(--color-border, currentcolor);
    flex-shrink: 0;
  }

  .toolbar-group {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .toolbar-hint {
    font-size: 13px;
    color: var(--color-ink-muted, canvastext);
  }

  .tool-btn {
    padding: 6px 10px;
    border-radius: var(--radius-row);
    border: 1px solid var(--color-border, currentcolor);
    background: var(--color-surface, canvas);
    color: var(--color-ink, canvastext);
    font-size: 12px;
    cursor: pointer;
  }

  .tool-btn[aria-pressed="true"],
  .tool-btn.primary {
    background: var(--color-accent, highlight);
    border-color: var(--color-accent, highlight);
    color: var(--color-on-accent, highlighttext);
  }

  .tool-btn.ghost {
    background: transparent;
  }

  .tool-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .color-swatch {
    width: 20px;
    height: 20px;
    border-radius: 999px;
    border: 2px solid transparent;
    cursor: pointer;
  }

  .color-swatch[aria-pressed="true"] {
    border-color: var(--color-ink, canvastext);
  }

  .color-swatch[data-token="danger"] {
    background: var(--color-danger, mark);
  }

  .color-swatch[data-token="accent"] {
    background: var(--color-accent, highlight);
  }

  .color-swatch[data-token="warning"] {
    background: var(--color-warning, mark);
  }

  .color-swatch[data-token="success"] {
    background: var(--color-success, highlight);
  }

  .color-swatch[data-token="ink"] {
    background: var(--color-ink, canvastext);
  }

  .region-stage,
  .canvas-stage {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    position: relative;
  }

  .region-frame {
    position: relative;
    display: inline-block;
    cursor: crosshair;
    user-select: none;
  }

  .region-frame img {
    display: block;
    max-width: 100%;
    max-height: calc(100vh - 120px);
  }

  .region-selection {
    position: absolute;
    border: 2px solid var(--color-accent, highlight);
    background: color-mix(in srgb, var(--color-accent, highlight) 14%, transparent);
    pointer-events: none;
  }

  .region-badge {
    position: absolute;
    bottom: 4px;
    right: 4px;
    padding: 2px 6px;
    border-radius: 4px;
    font-size: 11px;
    background: var(--color-surface, canvas);
    color: var(--color-ink, canvastext);
  }

  .source-image {
    display: none;
  }

  .markup-canvas {
    max-width: 100%;
    max-height: calc(100vh - 120px);
    object-fit: contain;
    cursor: crosshair;
    border-radius: var(--radius-row);
    box-shadow: var(--shadow-tile);
  }

  .text-input-bar {
    position: absolute;
    bottom: 24px;
    left: 50%;
    transform: translateX(-50%);
    padding: 8px 12px;
    border-radius: var(--radius-row);
    background: var(--color-surface, canvas);
    border: 1px solid var(--color-border, currentcolor);
  }

  .text-input-bar input {
    min-width: 220px;
    background: transparent;
    border: none;
    color: var(--color-ink, canvastext);
    font-size: 13px;
    outline: none;
  }
</style>
