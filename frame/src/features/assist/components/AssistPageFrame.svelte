<script lang="ts">
  import type { Snippet } from "svelte";
  import type { ToolHostProps } from "$session/tool-drafts.svelte";
  import ToolDockButton from "$session/ToolDockButton.svelte";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import Menu, { type MenuEntry } from "$shared/ui/Menu";
  import * as m from "$shared/i18n/messages";
  import { ArrowLeft02Icon, MoreHorizontalIcon } from "../lib/icons";

  /**
   * Ask Zephium in full (T-793): the frame the panel is drawn in when it has a
   * page of its own. The toolbar matches the other tools' pages (Back, the
   * name, Side panel); below it History stands as a column while there is
   * room, and the chat uses the rest, centred, up to a wide lane (T-835).
   */
  let {
    onclose,
    actions,
    more = [],
    moreLabel,
    onmore,
    side,
    onwide,
    children,
    footer,
  }: ToolHostProps & {
    caption?: boolean;
    scrolls?: boolean;
    actions?: Snippet;
    more?: MenuEntry[];
    moreLabel?: string;
    onmore?: (id: string) => void;
    closeLabel?: string;
    onexpand?: () => void;
    side?: Snippet;
    onwide?: (wide: boolean) => void;
    footer?: Snippet;
    children?: Snippet;
  } = $props();

  /** Room for History beside a chat at its full lane. */
  const WIDE = 900;

  let body = $state<HTMLElement>();
  $effect(() => {
    const element = body;
    if (!element) return;
    let last: boolean | null = null;
    const observer = new ResizeObserver(([entry]) => {
      const next = (entry?.contentRect.width ?? 0) >= WIDE;
      if (next === last) return;
      last = next;
      onwide?.(next);
    });
    observer.observe(element);
    return () => observer.disconnect();
  });
</script>

<section class="library-shell assist-page" aria-label={m.panel_ask_zephium()} data-assist-page>
  <header class="internal-toolbar">
    <IconButton icon={ArrowLeft02Icon} label={m.settings_back()} onclick={onclose} /><span
      class="toolbar-current">{m.panel_ask_zephium()}</span
    ><ToolDockButton tool="ai" />
    <span class="toolbar-gap"></span>
    {#if actions}{@render actions()}{/if}
    {#if more.length > 0}<Menu
        label={moreLabel ?? m.tool_more()}
        entries={more}
        align="end"
        triggerClass="assist-page-more"
        onselect={(id) => onmore?.(id)}
        >{#snippet trigger()}<Icon icon={MoreHorizontalIcon} size={16} />{/snippet}</Menu
      >{/if}
  </header>
  <div class="body" bind:this={body} data-tauri-drag-region="false">
    {#if side}<div class="side" data-assist-side>{@render side()}</div>{/if}
    <div class="main">
      {#if children}{@render children()}{/if}
      {#if footer}{@render footer()}{/if}
    </div>
  </div>
</section>

<style>
  .toolbar-gap {
    flex: 1;
  }

  /* The More button matches the tools' own (`.tool-overflow`). */
  .internal-toolbar :global(.assist-page-more) {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 28px;
    block-size: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-muted);
    cursor: default;
  }

  .internal-toolbar :global(.assist-page-more:hover),
  .internal-toolbar :global(.assist-page-more[data-state="open"]) {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .internal-toolbar :global(.assist-page-more:focus-visible) {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .body {
    display: flex;
    flex: 1;
    min-block-size: 0;
  }

  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    inline-size: 280px;
    min-block-size: 0;
    padding-block-start: 4px;
    border-inline-end: 1px solid var(--color-hairline);
  }

  /* The chat's parts read this inset to use the space beside History: centred,
     at least 16px from each edge, up to a 1400px lane (T-835). The thread
     still scrolls from edge to edge. */
  .main {
    --assist-inset: max(16px, calc((100cqi - 1400px) / 2));

    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-inline-size: 0;
    min-block-size: 0;
    container-type: inline-size;
  }
</style>
