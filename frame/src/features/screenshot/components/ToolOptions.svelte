<script lang="ts">
  import {
    ArrowLeftRightIcon,
    ArrowUpRight01Icon,
    CircleIcon,
    MinusSignIcon,
    SquareIcon,
  } from "@hugeicons/core-free-icons";
  import type { IconSvgElement } from "@hugeicons/svelte";
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import { tooltip } from "$shared/ui/Tooltip";
  import type {
    ArrowHead,
    MarkupTool,
    ShapeForm,
    SizeStep,
    StrengthStep,
    TextSizeStep,
    ToolSettings,
  } from "../lib/markup-model";

  type Props = {
    tool: MarkupTool;
    /** The tool's button slot. The flyout hangs under it and ignores clicks on it. */
    anchor: HTMLElement | null;
    settings: ToolSettings;
    /** The flyout opened from the keyboard: move focus onto its chosen options. */
    focusOnOpen?: boolean;
    onclose: () => void;
  };

  let { tool, anchor, settings = $bindable(), focusOnOpen = false, onclose }: Props = $props();

  const GAP = 6;
  const MARGIN = 8;

  const SIZE_STEPS: readonly { id: SizeStep; label: () => string; dot: number }[] = [
    { id: "thin", label: m.screenshot_size_thin, dot: 4 },
    { id: "medium", label: m.screenshot_size_medium, dot: 8 },
    { id: "thick", label: m.screenshot_size_thick, dot: 12 },
  ];
  const STRENGTH_STEPS: readonly { id: StrengthStep; label: () => string; alpha: number }[] = [
    { id: "light", label: m.screenshot_strength_light, alpha: 0.3 },
    { id: "medium", label: m.screenshot_strength_medium, alpha: 0.6 },
    { id: "strong", label: m.screenshot_strength_strong, alpha: 1 },
  ];
  const TEXT_STEPS: readonly { id: TextSizeStep; label: () => string; font: number }[] = [
    { id: "small", label: m.screenshot_text_small, font: 11 },
    { id: "medium", label: m.screenshot_text_medium, font: 14 },
    { id: "large", label: m.screenshot_text_large, font: 18 },
  ];
  const HEADS: readonly { id: ArrowHead; label: () => string; icon: IconSvgElement }[] = [
    { id: "end", label: m.screenshot_arrow_end, icon: ArrowUpRight01Icon },
    { id: "both", label: m.screenshot_arrow_both, icon: ArrowLeftRightIcon },
    { id: "none", label: m.screenshot_arrow_none, icon: MinusSignIcon },
  ];
  const FORMS: readonly { id: ShapeForm; label: () => string; icon: IconSvgElement }[] = [
    { id: "rect", label: m.screenshot_shape_rect, icon: SquareIcon },
    { id: "ellipse", label: m.screenshot_shape_ellipse, icon: CircleIcon },
  ];

  const TOOL_LABELS: Record<MarkupTool, () => string> = {
    pen: m.screenshot_tool_pen,
    arrow: m.screenshot_tool_arrow,
    shape: m.screenshot_tool_shape,
    highlighter: m.screenshot_tool_highlighter,
    text: m.screenshot_tool_text,
  };

  let panelEl = $state<HTMLDivElement | null>(null);

  // The flyout is a manual popover: it paints in the top layer over the image, takes no
  // room in the page and leaves its neighbours where they are (DEC-022).
  function place() {
    if (!panelEl || !anchor) return;
    const rect = anchor.getBoundingClientRect();
    const width = panelEl.getBoundingClientRect().width;
    const left = Math.max(
      MARGIN,
      Math.min(rect.left + rect.width / 2 - width / 2, window.innerWidth - width - MARGIN),
    );
    panelEl.style.left = `${Math.round(left)}px`;
    panelEl.style.top = `${Math.round(rect.bottom + GAP)}px`;
  }

  $effect(() => {
    const el = panelEl;
    if (!el) return;
    void tool;
    void anchor;
    if (typeof el.showPopover === "function" && !el.matches(":popover-open")) {
      el.showPopover();
    }
    place();
  });

  $effect(() => {
    const el = panelEl;
    if (!el || !focusOnOpen) return;
    el.querySelector<HTMLElement>('button[aria-pressed="true"]')?.focus();
  });

  function outsidePress(event: PointerEvent) {
    const target = event.target as Node | null;
    if (!target) return;
    if (panelEl?.contains(target) || anchor?.contains(target)) return;
    onclose();
  }
</script>

<svelte:window onpointerdowncapture={outsidePress} onresize={place} />

<div
  class="tool-options"
  popover="manual"
  role="group"
  aria-label={m.screenshot_tool_options({ tool: TOOL_LABELS[tool]() })}
  data-testid="screenshot-tool-options"
  bind:this={panelEl}
>
  {#snippet sizeRow(label: string, current: SizeStep, pick: (id: SizeStep) => void)}
    <div class="option-row" role="group" aria-label={label}>
      {#each SIZE_STEPS as step (step.id)}
        <button
          type="button"
          class="option-btn"
          aria-label={step.label()}
          aria-pressed={current === step.id}
          use:tooltip={{ label: step.label() }}
          onclick={() => pick(step.id)}
        >
          <span class="width-dot" style:--dot-size="{step.dot}px"></span>
        </button>
      {/each}
    </div>
  {/snippet}

  {#if tool === "arrow"}
    <div class="option-row" role="group" aria-label={m.screenshot_tool_arrow()}>
      {#each HEADS as head (head.id)}
        <button
          type="button"
          class="option-btn"
          aria-label={head.label()}
          aria-pressed={settings.arrow.head === head.id}
          use:tooltip={{ label: head.label() }}
          onclick={() => (settings.arrow.head = head.id)}
        >
          <Icon icon={head.icon} size={18} />
        </button>
      {/each}
    </div>
    {@render sizeRow(
      m.screenshot_thickness(),
      settings.arrow.width,
      (id) => (settings.arrow.width = id),
    )}
  {:else if tool === "shape"}
    <div class="option-row" role="group" aria-label={m.screenshot_tool_shape()}>
      {#each FORMS as form (form.id)}
        <button
          type="button"
          class="option-btn"
          aria-label={form.label()}
          aria-pressed={settings.shape.form === form.id}
          use:tooltip={{ label: form.label() }}
          onclick={() => (settings.shape.form = form.id)}
        >
          <Icon icon={form.icon} size={18} />
        </button>
      {/each}
    </div>
    {@render sizeRow(
      m.screenshot_thickness(),
      settings.shape.width,
      (id) => (settings.shape.width = id),
    )}
  {:else if tool === "pen"}
    {@render sizeRow(
      m.screenshot_thickness(),
      settings.pen.width,
      (id) => (settings.pen.width = id),
    )}
  {:else if tool === "highlighter"}
    {@render sizeRow(
      m.screenshot_thickness(),
      settings.highlighter.width,
      (id) => (settings.highlighter.width = id),
    )}
    <div class="option-row" role="group" aria-label={m.screenshot_strength()}>
      {#each STRENGTH_STEPS as step (step.id)}
        <button
          type="button"
          class="option-btn"
          aria-label={step.label()}
          aria-pressed={settings.highlighter.strength === step.id}
          use:tooltip={{ label: step.label() }}
          onclick={() => (settings.highlighter.strength = step.id)}
        >
          <span class="width-dot" style:--dot-size="12px" style:opacity={step.alpha}></span>
        </button>
      {/each}
    </div>
  {:else if tool === "text"}
    <div class="option-row" role="group" aria-label={m.screenshot_text_size()}>
      {#each TEXT_STEPS as step (step.id)}
        <button
          type="button"
          class="option-btn"
          aria-label={step.label()}
          aria-pressed={settings.text.size === step.id}
          use:tooltip={{ label: step.label() }}
          onclick={() => (settings.text.size = step.id)}
        >
          <span class="text-glyph" style:font-size="{step.font}px" aria-hidden="true">A</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .tool-options {
    /* Reset the UA [popover] rules (inset 0, margin auto, overflow auto) so the
       script-set left and top place it under the tool button. */
    position: fixed;
    inset: auto;
    margin: 0;
    overflow: visible;
    box-sizing: border-box;
    display: none;
    flex-direction: column;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-float, var(--color-menu));
    color: var(--color-text);
    box-shadow: var(--shadow-menu);
  }

  .tool-options:popover-open {
    display: flex;
  }

  .option-row {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .option-btn {
    display: grid;
    place-items: center;
    inline-size: 32px;
    block-size: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .option-btn:hover {
    background: var(--color-fill-hover);
  }

  .option-btn[aria-pressed="true"] {
    background: var(--row-active);
    box-shadow: var(--row-rim);
  }

  .option-btn:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: -2px;
  }

  .width-dot {
    inline-size: var(--dot-size);
    block-size: var(--dot-size);
    border-radius: 50%;
    background: currentcolor;
  }

  .text-glyph {
    font-weight: 600;
    line-height: 1;
  }

  @media (forced-colors: active) {
    .option-btn[aria-pressed="true"] {
      outline: 2px solid Highlight;
    }
  }
</style>
