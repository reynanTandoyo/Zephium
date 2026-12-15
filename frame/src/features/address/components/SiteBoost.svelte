<script lang="ts">
  import {
    Add01Icon,
    ArrowReloadHorizontalIcon,
    MinusSignIcon,
    Moon02Icon,
    SparklesIcon,
  } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { tabs } from "$domain/tabs";
  import { commands, type SiteBoostFontV1 } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";

  let {
    open,
    zoom,
    standardZoom,
  }: {
    open: boolean;
    zoom: number | null;
    standardZoom: number;
  } = $props();

  const FONTS: { id: SiteBoostFontV1; label: () => string }[] = [
    { id: "default", label: () => m.boost_font_default() },
    { id: "sans", label: () => m.boost_font_sans() },
    { id: "serif", label: () => m.boost_font_serif() },
    { id: "mono", label: () => m.boost_font_mono() },
    { id: "dyslexia", label: () => m.boost_font_dyslexia() },
  ];

  let expanded = $state(false);
  let forceDark = $state(false);
  let font = $state<SiteBoostFontV1>("default");
  let busy = $state(false);
  let loadSeq = 0;

  let activeTabId = $derived(tabs.activeId());
  let zoomed = $derived(zoom !== null && zoom !== standardZoom);
  let active = $derived(forceDark || font !== "default" || zoomed);

  $effect(() => {
    if (!open) {
      expanded = false;
      return;
    }
    const tabId = activeTabId;
    if (!tabId) return;
    const seq = ++loadSeq;
    void commands
      .siteBoostGet(tabId)
      .then((state) => {
        if (seq !== loadSeq) return;
        forceDark = state.force_dark;
        font = state.font;
      })
      .catch(() => {});
  });

  async function applyBoost(nextDark: boolean, nextFont: SiteBoostFontV1) {
    const tabId = activeTabId;
    if (!tabId || busy) return;
    busy = true;
    forceDark = nextDark;
    font = nextFont;
    try {
      const updated = await commands.siteBoostSet(tabId, nextDark, nextFont);
      forceDark = updated.force_dark;
      font = updated.font;
    } catch {
      // Keep last known state; next open will resync from Rust.
    } finally {
      busy = false;
    }
  }

  async function resetBoost() {
    await applyBoost(false, "default");
    if (zoomed) {
      void commands.runCommand("zoom.reset");
    }
  }

  const stepZoom = (command: "zoom.in" | "zoom.out") => void commands.runCommand(command);
</script>

<div class="boost">
  <button
    type="button"
    class="ui-menu-item row"
    aria-expanded={expanded}
    onclick={() => (expanded = !expanded)}
  >
    <span class="ui-menu-icon" aria-hidden="true"><Icon icon={SparklesIcon} size={16} /></span>
    <span class="label">{m.boost_title()}</span>
    {#if active}
      <span class="badge" aria-hidden="true">{m.boost_active()}</span>
    {/if}
  </button>

  {#if expanded}
    <div class="panel" role="group" aria-label={m.boost_title()}>
      <div class="setting">
        <span class="setting-label">
          <Icon icon={Moon02Icon} size={14} />
          {m.boost_force_dark()}
        </span>
        <button
          type="button"
          role="switch"
          class="switch"
          aria-checked={forceDark}
          aria-label={m.boost_force_dark()}
          disabled={busy}
          onclick={() => void applyBoost(!forceDark, font)}
        >
          <span class="thumb"></span>
        </button>
      </div>

      <div class="setting-stack">
        <span class="setting-label">{m.boost_font()}</span>
        <div class="font-grid" role="radiogroup" aria-label={m.boost_font()}>
          {#each FONTS as option (option.id)}
            <button
              type="button"
              role="radio"
              class="chip"
              class:selected={font === option.id}
              aria-checked={font === option.id}
              disabled={busy}
              onclick={() => void applyBoost(forceDark, option.id)}
            >
              {option.label()}
            </button>
          {/each}
        </div>
      </div>

      <div class="setting">
        <span class="setting-label">{m.boost_text_size()}</span>
        <div class="controls">
          <IconButton
            icon={MinusSignIcon}
            size={14}
            buttonSize={24}
            label={m.command_zoom_out()}
            onclick={() => stepZoom("zoom.out")}
          />
          <output class="zoom-readout" aria-live="polite"
            >{m.zoom_percent({ percent: zoom ?? standardZoom })}</output
          >
          <IconButton
            icon={Add01Icon}
            size={14}
            buttonSize={24}
            label={m.command_zoom_in()}
            onclick={() => stepZoom("zoom.in")}
          />
        </div>
      </div>

      <div class="footer">
        <Button size="compact" disabled={busy || !active} onclick={() => void resetBoost()}>
          <Icon icon={ArrowReloadHorizontalIcon} size={13} />
          {m.boost_reset()}
        </Button>
      </div>
    </div>
  {/if}
</div>

<style>
  .boost {
    display: flex;
    flex-direction: column;
    min-inline-size: 0;
  }

  .row {
    inline-size: 100%;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: var(--text-body);
    font-weight: 450;
    text-align: start;
  }

  .row:focus-visible,
  .row:hover {
    background: var(--row-active);
  }

  .row:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .label {
    flex: 1;
    min-inline-size: 0;
  }

  .badge {
    font-size: var(--text-micro);
    color: var(--color-accent);
    font-weight: 500;
  }

  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 8px var(--menu-item-inset) 10px;
    border-block-start: 1px solid var(--color-border-subtle);
  }

  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .setting-stack {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .setting-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-label);
    color: var(--color-muted);
    font-weight: 500;
  }

  .switch {
    position: relative;
    inline-size: 32px;
    block-size: 18px;
    border-radius: 999px;
    border: 1px solid var(--color-border);
    background: var(--color-surface-subtle);
    padding: 0;
    cursor: pointer;
    flex-shrink: 0;
  }

  .switch[aria-checked="true"] {
    background: var(--color-accent);
    border-color: var(--color-accent);
  }

  .switch:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .thumb {
    position: absolute;
    inset-block-start: 2px;
    inset-inline-start: 2px;
    inline-size: 12px;
    block-size: 12px;
    border-radius: 50%;
    background: var(--color-text);
    transition: transform var(--motion-fast, 120ms) ease;
  }

  .switch[aria-checked="true"] .thumb {
    transform: translateX(14px);
    background: var(--color-surface);
  }

  .font-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .chip {
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    padding: 3px 8px;
    cursor: pointer;
  }

  .chip:hover {
    background: var(--row-active);
  }

  .chip.selected {
    background: var(--color-accent);
    border-color: var(--color-accent);
    color: var(--color-surface);
  }

  .chip:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .zoom-readout {
    min-inline-size: 40px;
    text-align: center;
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    color: var(--color-text);
  }

  .footer {
    display: flex;
    justify-content: flex-end;
  }
</style>
