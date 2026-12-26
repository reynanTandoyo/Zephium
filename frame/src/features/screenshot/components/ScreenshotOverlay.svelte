<script lang="ts">
  import {
    ArrowDown01Icon,
    ArrowLeftRightIcon,
    ArrowUpRight01Icon,
    BrowserIcon,
    Cancel01Icon,
    CircleIcon,
    Copy01Icon,
    CropIcon,
    Download04Icon,
    HighlighterIcon,
    MinusSignIcon,
    PenTool01Icon,
    Redo02Icon,
    ScrollVerticalIcon,
    SquareIcon,
    TextIcon,
    Undo02Icon,
  } from "@hugeicons/core-free-icons";
  import { tick } from "svelte";
  import type { IconSvgElement } from "@hugeicons/svelte";
  import * as m from "$shared/i18n/messages";
  import type { ScreenshotSaveOutcomeView } from "$shared/ipc/bindings";
  import { effectiveWidth, isHidden } from "$session/sidebar-mode.svelte";
  import { acceleratorKeys } from "$shared/lib/accelerator";
  import { IS_MAC } from "$shared/platform";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { tooltip } from "$shared/ui/Tooltip";
  import {
    canRedo,
    canUndo,
    emptyHistory,
    pushShape,
    redoShape,
    undoShape,
    type MarkupHistory,
  } from "../lib/markup-history";
  import {
    HIGHLIGHTER_STRENGTHS,
    HIGHLIGHTER_WIDTHS,
    MARKUP_COLOR_TOKENS,
    STROKE_WIDTHS,
    TEXT_SIZES,
    cropImageToDataUrl,
    defaultToolSettings,
    drawShape,
    normalizeCropBox,
    renderAnnotatedCanvas,
    resolveTokenColor,
    scaleForImage,
    type CropBox,
    type MarkupColorToken,
    type MarkupShape,
    type MarkupTool,
    type Point,
    type ToolSettings,
  } from "../lib/markup-model";
  import type { ScreenshotStore } from "../lib/screenshot-store.svelte";
  import ToolOptions from "./ToolOptions.svelte";

  const TOOLS: readonly { id: MarkupTool; label: () => string }[] = [
    { id: "pen", label: m.screenshot_tool_pen },
    { id: "arrow", label: m.screenshot_tool_arrow },
    { id: "shape", label: m.screenshot_tool_shape },
    { id: "highlighter", label: m.screenshot_tool_highlighter },
    { id: "text", label: m.screenshot_tool_text },
  ];

  /** The arrow's icon follows its head, the shape's icon follows its form. */
  function toolIcon(id: MarkupTool, chosen: ToolSettings): IconSvgElement {
    switch (id) {
      case "pen":
        return PenTool01Icon;
      case "arrow":
        return chosen.arrow.head === "both"
          ? ArrowLeftRightIcon
          : chosen.arrow.head === "none"
            ? MinusSignIcon
            : ArrowUpRight01Icon;
      case "shape":
        return chosen.shape.form === "ellipse" ? CircleIcon : SquareIcon;
      case "highlighter":
        return HighlighterIcon;
      case "text":
        return TextIcon;
    }
  }

  const COLOR_LABELS: Record<MarkupColorToken, () => string> = {
    danger: m.screenshot_color_danger,
    accent: m.screenshot_color_accent,
    warning: m.screenshot_color_warning,
    success: m.screenshot_color_success,
    ink: m.screenshot_color_ink,
  };

  /** A text box on screen: its top-left corner, size and font size in CSS pixels. */
  type TextBox = { left: number; top: number; width: number; fontSize: number };

  /** Width of an empty text box, so its placeholder has room to show. */
  const EMPTY_TEXT_BOX_WIDTH = 230;
  /** Room after the last letter, so the caret is not clipped. */
  const TEXT_CARET_ROOM = 4;
  /** Measures typed text in the font it is drawn with (the same font string as drawShape). */
  const measureContext =
    typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d");

  const undoKeys = acceleratorKeys("CmdOrCtrl+Z", IS_MAC).join(IS_MAC ? "" : "+");
  const redoKeys = acceleratorKeys(IS_MAC ? "CmdOrCtrl+Shift+Z" : "CmdOrCtrl+Y", IS_MAC).join(
    IS_MAC ? "" : "+",
  );

  type Props = {
    store: ScreenshotStore;
    onSave: (pngDataUrl: string) => Promise<ScreenshotSaveOutcomeView>;
    onNotice?: (message: string) => void;
  };

  let { store, onSave, onNotice }: Props = $props();

  /** The words need this much; a rail shows the button alone. */
  const NOTE_ROOM = 160;
  const column = $derived(isHidden() ? 0 : effectiveWidth());

  let overlayEl = $state<HTMLDivElement | null>(null);
  let regionImgEl = $state<HTMLImageElement | null>(null);
  let editorImgEl = $state<HTMLImageElement | null>(null);
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  /** A picture much taller than wide (a full page) is shown at the window's
   *  width and scrolls; squeezed into the height nothing could be read (T-1239). */
  let tall = $state(false);
  let stageEl = $state<HTMLDivElement | null>(null);
  let textInputEl = $state<HTMLInputElement | null>(null);

  let activeTool = $state<MarkupTool>("arrow");
  // Settings per tool, kept while the screenshot editor stays open.
  let toolSettings = $state<ToolSettings>(defaultToolSettings());
  let flyoutOpen = $state(false);
  let flyoutByKeyboard = $state(false);
  let toolSlots = $state<Partial<Record<MarkupTool, HTMLElement | null>>>({});
  let activeColor = $state<MarkupColorToken>("danger");
  let history = $state<MarkupHistory>(emptyHistory());
  const shapes = $derived(history.shapes);
  let draftShape = $state<MarkupShape | null>(null);
  let textDraft = $state<{ x: number; y: number; value: string } | null>(null);
  let saving = $state(false);
  let copying = $state(false);
  // Counts editor sessions. A save that is still waiting when the editor closes must not
  // keep Save disabled in the next session, nor close or report on the next editor.
  let session = 0;

  // Region selection drag state (in display CSS pixels relative to regionImgEl)
  let dragStart = $state<Point | null>(null);
  let dragCurrent = $state<Point | null>(null);

  const phase = $derived(store.phase());
  const dataUrl = $derived(store.dataUrl());
  const textBox = $derived(textDraft ? textBoxFor(textDraft) : null);
  const ended = $derived(store.ended());

  // Closing and capturing again can happen in one tick, so the phase never reads
  // anything but "editor"; the store's count of ended sessions still moves.
  $effect(() => {
    void ended;
    history = emptyHistory();
    draftShape = null;
    textDraft = null;
    flyoutOpen = false;
    session += 1;
    saving = false;
    copying = false;
  });

  $effect(() => {
    if (phase !== "editor") {
      history = emptyHistory();
      draftShape = null;
      textDraft = null;
      flyoutOpen = false;
      session += 1;
      saving = false;
      copying = false;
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
    tall = editorImgEl.naturalHeight > 2 * editorImgEl.naturalWidth;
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
      if (flyoutOpen) {
        closeFlyout(true);
      } else if (textDraft) {
        textDraft = null;
      } else {
        store.close();
      }
    } else if (phase === "editor" && !textDraft && (event.ctrlKey || event.metaKey)) {
      const key = event.key.toLowerCase();
      if (key === "z" && !event.shiftKey) {
        event.preventDefault();
        undo();
      } else if (
        (key === "z" && event.shiftKey) ||
        (key === "y" && event.ctrlKey && !event.shiftKey)
      ) {
        event.preventDefault();
        redo();
      }
    }
  }

  function closeFlyout(restoreFocus = false) {
    if (!flyoutOpen) return;
    flyoutOpen = false;
    flyoutByKeyboard = false;
    if (restoreFocus) toolSlots[activeTool]?.querySelector("button")?.focus();
  }

  function onToolClick(id: MarkupTool) {
    flyoutByKeyboard = false;
    if (activeTool === id) {
      flyoutOpen = !flyoutOpen;
    } else {
      activeTool = id;
      flyoutOpen = false;
    }
  }

  function onToolKeydown(event: KeyboardEvent, id: MarkupTool) {
    if (event.key !== "ArrowDown") return;
    event.preventDefault();
    activeTool = id;
    flyoutByKeyboard = true;
    flyoutOpen = true;
  }

  function undo() {
    history = undoShape(history);
  }

  function redo() {
    history = redoShape(history);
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

  // Capture keeps the drag going outside the canvas. A pointer that is already gone has no
  // capture to take or give back, and that must not stop the shape from being drawn.
  function capturePointer(pointerId: number) {
    try {
      canvasEl?.setPointerCapture(pointerId);
    } catch {
      // Drawing works without capture.
    }
  }

  function releasePointer(pointerId: number) {
    try {
      canvasEl?.releasePointerCapture(pointerId);
    } catch {
      // Nothing was captured.
    }
  }

  function imageScale(): number {
    return scaleForImage(canvasEl?.width ?? 0);
  }

  /**
   * A click on the canvas places an open text box first (typed text is kept, an empty box is
   * dropped), then the click does what the active tool does.
   */
  function onCanvasPointerDown(event: PointerEvent) {
    if (event.button !== 0) return;
    const pt = canvasPoint(event);
    if (!pt) return;
    closeFlyout();
    commitTextDraft();
    const scale = imageScale();
    if (activeTool === "text") {
      event.preventDefault();
      textDraft = { x: pt.x, y: pt.y, value: "" };
      void focusTextInput();
      return;
    }
    capturePointer(event.pointerId);
    if (activeTool === "pen") {
      draftShape = {
        kind: "pen",
        points: [pt],
        color: activeColor,
        width: STROKE_WIDTHS[toolSettings.pen.width] * scale,
      };
    } else if (activeTool === "arrow") {
      draftShape = {
        kind: "arrow",
        from: pt,
        to: pt,
        color: activeColor,
        width: STROKE_WIDTHS[toolSettings.arrow.width] * scale,
        head: toolSettings.arrow.head,
      };
    } else if (activeTool === "shape") {
      draftShape = {
        kind: toolSettings.shape.form,
        x: pt.x,
        y: pt.y,
        width: 0,
        height: 0,
        color: activeColor,
        strokeWidth: STROKE_WIDTHS[toolSettings.shape.width] * scale,
      };
    } else if (activeTool === "highlighter") {
      draftShape = {
        kind: "highlighter",
        points: [pt],
        color: activeColor,
        width: HIGHLIGHTER_WIDTHS[toolSettings.highlighter.width] * scale,
        opacity: HIGHLIGHTER_STRENGTHS[toolSettings.highlighter.strength],
      };
    }
  }

  function onCanvasPointerMove(event: PointerEvent) {
    if (!draftShape) return;
    const pt = canvasPoint(event);
    if (!pt) return;
    if (draftShape.kind === "arrow") {
      draftShape = { ...draftShape, to: pt };
    } else if (draftShape.kind === "rect" || draftShape.kind === "ellipse") {
      draftShape = {
        ...draftShape,
        width: pt.x - draftShape.x,
        height: pt.y - draftShape.y,
      };
    } else if (draftShape.kind === "pen" || draftShape.kind === "highlighter") {
      draftShape = { ...draftShape, points: [...draftShape.points, pt] };
    }
  }

  /** A click without a drag draws nothing, so it must not leave an invisible undo step. */
  function isDrawn(shape: MarkupShape): boolean {
    switch (shape.kind) {
      case "pen":
      case "highlighter":
        return shape.points.length >= 2;
      case "arrow":
        return Math.hypot(shape.to.x - shape.from.x, shape.to.y - shape.from.y) >= 2;
      case "rect":
      case "ellipse":
        return Math.abs(shape.width) >= 2 || Math.abs(shape.height) >= 2;
      case "text":
        return true;
    }
  }

  function onCanvasPointerUp(event: PointerEvent) {
    if (!draftShape) return;
    releasePointer(event.pointerId);
    if (isDrawn(draftShape)) history = pushShape(history, draftShape);
    draftShape = null;
  }

  function commitTextDraft() {
    if (!textDraft) return;
    const trimmed = textDraft.value.trim();
    if (trimmed) {
      history = pushShape(history, {
        kind: "text",
        x: textDraft.x,
        y: textDraft.y,
        text: trimmed,
        color: activeColor,
        fontSize: TEXT_SIZES[toolSettings.text.size] * imageScale(),
      });
    }
    textDraft = null;
  }

  async function focusTextInput() {
    await tick();
    textInputEl?.focus();
  }

  /** Enter places the text, Escape drops only this box and leaves the editor open. */
  function onTextKeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === "Enter") {
      event.preventDefault();
      commitTextDraft();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      textDraft = null;
    }
  }

  /** A click on the canvas must not blur the text box; the pointer handler places it. */
  function keepFocusOnCanvas(event: MouseEvent) {
    event.preventDefault();
  }

  /**
   * Where the text box sits on screen: its top-left corner on the click point, sized like the
   * text it will draw. Null until the canvas is laid out.
   */
  function textBoxFor(draft: { x: number; y: number; value: string }): TextBox | null {
    if (!canvasEl || !stageEl || canvasEl.width <= 0 || canvasEl.height <= 0) return null;
    const rect = canvasEl.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    const stageRect = stageEl.getBoundingClientRect();
    // Image pixels to CSS pixels on screen.
    const perX = rect.width / canvasEl.width;
    const perY = rect.height / canvasEl.height;
    // Absolute children are placed in the stage's padding box, which scrolls with its content.
    const left =
      rect.left - stageRect.left - stageEl.clientLeft + stageEl.scrollLeft + draft.x * perX;
    const top = rect.top - stageRect.top - stageEl.clientTop + stageEl.scrollTop + draft.y * perY;
    const fontSize = TEXT_SIZES[toolSettings.text.size] * imageScale() * perX;
    let width = EMPTY_TEXT_BOX_WIDTH;
    if (measureContext && draft.value) {
      measureContext.font = `600 ${fontSize}px system-ui, -apple-system, sans-serif`;
      width = measureContext.measureText(draft.value).width + TEXT_CARET_ROOM;
    }
    return { left, top, width, fontSize };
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

  /** The picture the picker already shows is the whole visible page: go on with it uncropped. */
  function useWholeVisiblePage() {
    if (dataUrl) store.applyRegionCrop(dataUrl);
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
    const started = session;
    saving = true;
    try {
      const out = renderAnnotatedCanvas(editorImgEl, shapes, resolveColor);
      const outcome = await onSave(out.toDataURL("image/png"));
      if (started !== session) return;
      if (outcome === "saved") {
        onNotice?.(m.screenshot_saved());
        store.close();
      } else if (outcome === "failed") {
        onNotice?.(m.screenshot_save_failed());
      }
    } catch {
      if (started === session) onNotice?.(m.screenshot_save_failed());
    } finally {
      if (started === session) saving = false;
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
    {#if phase === "capturing"}
      <div
        class="status-pill"
        data-testid="screenshot-capturing"
        data-narrow={column < NOTE_ROOM || undefined}
        style:inline-size={column > 0 ? `${column}px` : undefined}
      >
        <span class="status-words" role="status">{m.screenshot_capturing()}</span>
        <IconButton
          icon={Cancel01Icon}
          label={m.screenshot_close()}
          size={14}
          buttonSize={24}
          onclick={() => store.close()}
        />
      </div>
    {:else if phase === "region" && dataUrl}
      <div class="editor-shell">
        <div class="toolbar">
          <div class="toolbar-strip" role="toolbar" aria-label={m.screenshot_title()}>
            <!-- Dragging is what the picker does already: Area says so (T-1248). -->
            <button type="button" class="strip-btn" aria-pressed="true">
              <Icon icon={CropIcon} size={18} />{m.screenshot_use_area()}
            </button>
            <button type="button" class="strip-btn" onclick={useWholeVisiblePage}>
              <Icon icon={BrowserIcon} size={18} />{m.screenshot_use_visible()}
            </button>
            <button type="button" class="strip-btn" onclick={() => store.requestMode("full")}>
              <Icon icon={ScrollVerticalIcon} size={18} />{m.screenshot_use_full()}
            </button>
            <span class="toolbar-divider" aria-hidden="true"></span>
            <IconButton
              icon={Cancel01Icon}
              label={m.screenshot_close()}
              size={18}
              buttonSize={32}
              onclick={() => store.close()}
            />
          </div>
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
          {#if dragStart === null}
            <p class="region-hint">{m.screenshot_region_hint()}</p>
          {/if}
        </div>
      </div>
    {:else if phase === "editor" && dataUrl}
      <div class="editor-shell" data-testid="screenshot-editor">
        <div class="toolbar">
          <div class="toolbar-strip" role="toolbar" aria-label={m.screenshot_title()}>
            <div class="toolbar-group" role="group" aria-label={m.screenshot_tools()}>
              {#each TOOLS as tool (tool.id)}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <span
                  class="tool-slot"
                  bind:this={toolSlots[tool.id]}
                  onkeydown={(event) => onToolKeydown(event, tool.id)}
                >
                  <IconButton
                    icon={toolIcon(tool.id, toolSettings)}
                    label={tool.label()}
                    size={18}
                    buttonSize={32}
                    active={activeTool === tool.id}
                    onclick={() => onToolClick(tool.id)}
                  />
                  <span class="tool-chevron" aria-hidden="true">
                    <Icon icon={ArrowDown01Icon} size={10} />
                  </span>
                </span>
              {/each}
            </div>

            <span class="toolbar-divider" aria-hidden="true"></span>

            <div class="toolbar-group" role="group" aria-label={m.screenshot_colors()}>
              {#each MARKUP_COLOR_TOKENS as token (token)}
                <button
                  type="button"
                  class="color-swatch"
                  data-token={token}
                  aria-label={COLOR_LABELS[token]()}
                  aria-pressed={activeColor === token}
                  use:tooltip={{ label: COLOR_LABELS[token]() }}
                  onclick={() => (activeColor = token)}
                >
                  <span class="swatch-dot" style:background={resolveColor(token)}></span>
                </button>
              {/each}
            </div>

            <span class="toolbar-divider" aria-hidden="true"></span>

            <div class="toolbar-group">
              <IconButton
                icon={Undo02Icon}
                label={m.screenshot_undo()}
                keys={undoKeys}
                size={18}
                buttonSize={32}
                disabled={!canUndo(history)}
                onclick={undo}
              />
              <IconButton
                icon={Redo02Icon}
                label={m.screenshot_redo()}
                keys={redoKeys}
                size={18}
                buttonSize={32}
                disabled={!canRedo(history)}
                onclick={redo}
              />
            </div>

            <span class="toolbar-divider" aria-hidden="true"></span>

            <div class="toolbar-group">
              <IconButton
                icon={Copy01Icon}
                label={m.screenshot_copy()}
                size={18}
                buttonSize={32}
                pending={copying}
                onclick={copyToClipboard}
              />
              <IconButton
                icon={Download04Icon}
                label={m.screenshot_save()}
                size={18}
                buttonSize={32}
                pending={saving}
                onclick={saveImage}
              />
              <IconButton
                icon={Cancel01Icon}
                label={m.screenshot_close()}
                size={18}
                buttonSize={32}
                onclick={() => store.close()}
              />
            </div>
          </div>
        </div>

        {#if flyoutOpen}
          <ToolOptions
            tool={activeTool}
            anchor={toolSlots[activeTool] ?? null}
            bind:settings={toolSettings}
            focusOnOpen={flyoutByKeyboard}
            onclose={() => closeFlyout()}
          />
        {/if}

        <div class="canvas-stage" class:tall bind:this={stageEl}>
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
            onmousedown={keepFocusOnCanvas}
            onpointerdown={onCanvasPointerDown}
            onpointermove={onCanvasPointerMove}
            onpointerup={onCanvasPointerUp}
          ></canvas>
          {#if textDraft && textBox}
            <input
              bind:this={textInputEl}
              type="text"
              class="text-draft"
              bind:value={textDraft.value}
              placeholder={m.screenshot_text_placeholder()}
              aria-label={m.screenshot_tool_text()}
              autocomplete="off"
              spellcheck="false"
              style:left="{textBox.left}px"
              style:top="{textBox.top}px"
              style:width="{textBox.width}px"
              style:font-size="{textBox.fontSize}px"
              style:color={resolveColor(activeColor)}
              onkeydown={onTextKeydown}
              onblur={commitTextDraft}
            />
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

  /* The page lies over the chrome while it is captured, up to the window's
     edge when it is maximised. The sidebar's column is never covered, so the
     note and its way out stand there (T-1261); without a column, on top. */
  .status-pill {
    position: absolute;
    inset-block-start: 4px;
    inset-inline-start: 8px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    block-size: 28px;
    padding-inline: 12px 2px;
    border-radius: var(--radius-row);
    background: var(--color-control);
    color: var(--color-text);
    font-size: 13px;
    white-space: nowrap;
    box-sizing: border-box;
  }

  .status-pill[data-narrow] {
    padding-inline: 0;
  }

  .status-words {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status-pill[data-narrow] .status-words {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    clip-path: inset(50%);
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
    flex: none;
    align-items: center;

    /* Centred while it fits; in a narrow window the strip starts at the left
       and scrolls, so no button is pushed out of reach. */
    justify-content: safe center;
    overflow-x: auto;
    block-size: 52px;
    padding-inline: 16px;
    background: var(--color-surface);
    border-bottom: 1px solid var(--color-border);
  }

  .toolbar-strip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    block-size: 40px;
    padding-inline: 4px;
    border-radius: var(--radius-control);
    background: var(--color-control);
    box-shadow: var(--shadow-tile);
  }

  .toolbar-group {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .tool-slot {
    position: relative;
    display: inline-flex;
    flex: none;
  }

  /* A hint that the tool has settings. It sits inside the button's 32px box, so the
     strip keeps its width, and it passes clicks through to the button. */
  .tool-chevron {
    position: absolute;
    inset-inline-end: 1px;
    inset-block-end: 1px;
    display: grid;
    place-items: center;
    inline-size: 10px;
    block-size: 10px;
    color: var(--color-muted);
    pointer-events: none;
  }

  .toolbar-divider {
    inline-size: 1px;
    block-size: 20px;
    background: var(--color-border);
    flex: none;
  }

  .strip-btn {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 7px;
    block-size: 32px;
    padding-inline: 10px 12px;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-muted);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
  }

  .strip-btn:hover {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .strip-btn[aria-pressed="true"] {
    background: var(--color-fill-active);
    color: var(--color-text);
    cursor: default;
  }

  .strip-btn:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: -2px;
  }

  .color-swatch {
    display: grid;
    place-items: center;
    inline-size: 32px;
    block-size: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    cursor: pointer;
  }

  .color-swatch:hover {
    background: var(--color-fill-hover);
  }

  .color-swatch:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: -2px;
  }

  .swatch-dot {
    inline-size: 16px;
    block-size: 16px;
    border-radius: 999px;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-text) 25%, transparent);
  }

  .color-swatch[aria-pressed="true"] .swatch-dot {
    box-shadow:
      0 0 0 2px var(--color-control),
      0 0 0 4px var(--color-text);
  }

  @media (forced-colors: active) {
    .color-swatch[aria-pressed="true"] {
      outline: 2px solid Highlight;
    }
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

  /* Over the page, out of the way of the drag that may start on it. */
  .region-hint {
    position: absolute;
    inset-block-start: 50%;
    inset-inline-start: 50%;
    margin: 0;
    padding: 9px 16px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--color-surface) 92%, transparent);
    color: var(--color-text);
    font-size: 13px;
    white-space: nowrap;
    box-shadow: var(--shadow-tile);
    pointer-events: none;
    transform: translate(-50%, -50%);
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

  .canvas-stage.tall {
    align-items: flex-start;
  }

  .tall .markup-canvas {
    flex: none;
    max-height: none;
  }

  /* The box sits on the click point and types like the text it places: no fill, a dashed
     outline, and the size and colour are set inline from the chosen settings. */
  .text-draft {
    position: absolute;
    z-index: 1;
    box-sizing: content-box;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: transparent;
    font-family:
      system-ui,
      -apple-system,
      sans-serif;
    font-weight: 600;
    line-height: 1;
    outline: 1px dashed var(--color-muted);
    outline-offset: 3px;
  }

  .text-draft::placeholder {
    color: var(--color-muted);
    font-size: 13px;
    font-weight: 400;
  }
</style>
