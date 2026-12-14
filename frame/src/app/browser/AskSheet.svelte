<script lang="ts">
  import { untrack } from "svelte";
  import LazyView from "$shared/ui/LazyView";
  import { loadToolSlot } from "$features/tools";
  import { tabs } from "$domain/tabs";
  import * as toolHost from "$session/tools.svelte";
  import * as m from "$shared/i18n/messages";

  // A tool over a page that has no tool column of its own (Mail, Calendar, Work;
  // Ask also over Settings): the same panel as in Browse, laid over the start edge
  // of the stage. It is a layer, so the page beneath never moves or resizes
  // (DEC-022), and opening the tool never leaves the view (DEC-074).
  // A web panel (T-957) stands in the tool column itself, never as a sheet.
  const kind = $derived.by(() => {
    const active = toolHost.overPage() ? toolHost.activeTool() : null;
    return active === "web" ? null : active;
  });
  const shown = $derived(kind !== null);

  // Whatever held focus when the panel was asked for gets it back on close.
  let opener: HTMLElement | null = null;
  $effect(() => {
    if (!shown) return;
    const active = untrack(() => document.activeElement);
    opener = active instanceof HTMLElement && active !== document.body ? active : null;
    return () => {
      const back = opener;
      opener = null;
      // After the sheet has left the document, or the focus would land in it.
      queueMicrotask(() => {
        if (back?.isConnected) back.focus();
      });
    };
  });
</script>

{#if kind !== null}
  <aside
    class="ask-sheet"
    aria-label={kind === "ai" ? m.tool_zephium() : undefined}
    data-ask-sheet
    data-tool={kind}
  >
    <LazyView
      loader={loadToolSlot}
      loadingLabel={m.surface_loading()}
      failureLabel={m.surface_render_failed()}
      retryLabel={m.surface_retry()}
      >{#snippet children(View)}<View
          tool={kind}
          profile={tabs.profile()?.id ?? "unbound"}
          onclose={toolHost.close}
        />{/snippet}</LazyView
    >
  </aside>
{/if}

<style>
  /* A layer at the inline start of the stage column. Opacity only; the page
     under it keeps its own box. */
  .ask-sheet {
    position: absolute;
    z-index: 30;
    inset-block: var(--caption-height, 0) var(--sidebar-inset, 0);
    inset-inline-start: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    inline-size: 372px;
    max-inline-size: 100%;
    min-block-size: 0;
    overflow: hidden;
    border-radius: var(--content-radius);
    background: var(--color-surface);
    box-shadow:
      var(--shine-top),
      inset 0 0 0 0.5px var(--color-border),
      var(--shadow-raised);
    animation: ask-sheet-in var(--motion-base) var(--ease-emphasized) backwards;
  }

  /* The assistant's conversation breathes wider than a list (as in the column). */
  .ask-sheet:not([data-tool="ai"]) {
    inline-size: 336px;
  }

  @keyframes ask-sheet-in {
    from {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .ask-sheet {
      animation: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .ask-sheet {
    animation: none;
  }
</style>
