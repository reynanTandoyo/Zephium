<script lang="ts">
  import {
    ArrowUpRight01Icon,
    Cancel01Icon,
    LayoutTwoColumnIcon,
  } from "@hugeicons/core-free-icons";
  import { layout } from "$domain/layout";
  import { glance as glanceCommands } from "$domain/glance";
  import IconButton from "$shared/ui/IconButton";
  import * as m from "$shared/i18n/messages";

  /**
   * Fork (T-948): the toolbar of a Glance. The previewed page is native, laid
   * out by Rust in its own rounded rect over the dimmed page; only this bar is
   * drawn here, in the cut-out Rust gives the chrome above it. It names the
   * page and offers the three ways out: keep it as a tab, keep it beside the
   * page it came from, or close it, which ends the page. An extension's
   * passkey page (T-1190) goes by the extension's name and has no split.
   */
  const bar = $derived(layout.glance());

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented || !bar) return;
    event.preventDefault();
    glanceCommands.act("close", bar.generation);
  }
</script>

<svelte:window {onkeydown} />

{#if bar}
  <div
    class="glance-bar"
    role="toolbar"
    aria-label={bar.popout ? bar.host || bar.title : m.glance_label()}
    data-glance={bar.tab}
    style:left={`${bar.x}px`}
    style:top={`${bar.y}px`}
    style:width={`${bar.width}px`}
    style:height={`${bar.height}px`}
  >
    <div class="glance-name">
      <span class="glance-title" title={bar.title || bar.host}
        >{bar.title || bar.host || m.glance_loading()}</span
      >
      {#if bar.title && bar.host && bar.title !== bar.host}<span class="glance-host"
          >{bar.host}</span
        >{/if}
    </div>
    <IconButton
      icon={ArrowUpRight01Icon}
      label={m.glance_open_tab()}
      onclick={() => glanceCommands.act("open_as_tab", bar.generation)}
    />
    {#if !bar.popout}
      <IconButton
        icon={LayoutTwoColumnIcon}
        label={m.glance_open_split()}
        onclick={() => glanceCommands.act("open_in_split", bar.generation)}
      />
    {/if}
    <IconButton
      icon={Cancel01Icon}
      label={bar.popout ? m.window_close() : m.glance_close()}
      keys="Esc"
      onclick={() => glanceCommands.act("close", bar.generation)}
    />
  </div>
{/if}

<style>
  /* Fixed to the cut-out Rust opened for it: the bar never moves what is
     around it, and nothing else of the chrome shows over the page here. */
  .glance-bar {
    position: fixed;
    z-index: 60;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 4px;
    padding-inline: 14px 8px;
    border-radius: var(--radius-capsule, 999px);
    background: var(--color-surface, canvas);
    box-shadow: var(--shadow-tile);
  }

  .glance-name {
    display: flex;
    flex: 1;
    align-items: baseline;
    gap: 8px;
    min-inline-size: 0;
    overflow: hidden;
    white-space: nowrap;
  }

  .glance-title {
    min-inline-size: 0;
    overflow: hidden;
    color: var(--color-text);
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
  }

  .glance-host {
    flex: none;
    color: var(--color-label-secondary);
    font-size: 12px;
  }
</style>
