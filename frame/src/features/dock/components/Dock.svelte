<script lang="ts">
  import type { Snippet } from "svelte";
  import ToolShelf from "./ToolShelf.svelte";
  import DockFold from "./DockFold.svelte";
  import { dockFold } from "../lib/dock-fold.svelte";

  let {
    sites,
    above,
    pins,
    compact = false,
    roomy = false,
    tools = true,
    foldable = false,
  }: {
    sites?: Snippet;
    /** Kept sites that did not fit beside the shelf, in rows over it. */
    above?: Snippet;
    /** Pinned extension buttons: one fixed row (rail: column) over the kept sites. */
    pins?: Snippet;
    compact?: boolean;
    /** At rail width with a tool beside it, the profile's stack has room. */
    roomy?: boolean;
    /** The profile and its tools; Work keeps its own on the canvas. */
    tools?: boolean;
    /** Fork (T-825): Mail, Calendar and Work fold the rail's extensions and
     *  Essentials away behind a small toggle in the rule's place. */
    foldable?: boolean;
  } = $props();
</script>

<!--
  The base of the column. Its bottom row is the mini-apps and as many kept
  sites as fit beside them; the rest of the sites stack in full-width rows
  above, growing upwards, so the shelf never moves and the column above only
  gives up a row when a whole row has been filled.
-->
<!-- The base of the column settles last, once the list above it has. -->
<footer
  class="dock"
  data-compact={compact}
  data-folded={(compact && foldable && dockFold.folded) || undefined}
  data-cascade
  style:--cascade={8}
>
  {#if pins}<div class="dock-pins" data-dock-pins>{@render pins()}</div>{/if}
  {#if above}<div class="dock-above" data-under-panel>{@render above()}</div>{/if}
  <!-- In the row the profile leads; down the rail it closes the column. -->
  <div class="dock-base">
    {#if tools && !compact}<ToolShelf />
      <span class="dock-rule" aria-hidden="true"></span>{/if}
    {#if sites}<div class="dock-sites-slot">
        {@render sites()}
      </div>{/if}
    {#if tools && compact}{#if foldable}<DockFold />{:else}<span
          class="dock-rule"
          aria-hidden="true"
        ></span>{/if}<ToolShelf compact {roomy} />{/if}
  </div>
</footer>

<style>
  .dock {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: var(--dock-gap);
    margin-block-start: 8px;
    padding: 0 var(--sidebar-inset) var(--sidebar-inset);
  }

  /* Pinned extensions: their own row over the kept sites, empty and gone
     when nothing is pinned. The dock grows upwards, so the kept sites and the
     shelf never move when it appears; only the tab list's free end gives way. */
  .dock-pins {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
  }

  .dock-pins:not(:has(> *)) {
    display: none;
  }

  .dock[data-compact="true"] .dock-pins {
    flex-flow: column nowrap;
    justify-content: center;
  }

  .dock-above {
    display: flex;
    flex-direction: column;
    gap: var(--dock-gap);
  }

  .dock-above:not(:has(> :not([hidden]))) {
    display: none;
  }

  .dock-base {
    display: flex;
    align-items: center;
    gap: var(--dock-shelf-gap);
  }

  /* Ours on one side of the rule, the web's on the other. */
  .dock-rule {
    flex: none;
    align-self: center;
    width: 1px;
    height: calc(var(--dock-tile) - 14px);
    border-radius: var(--radius-capsule);
    background: var(--color-border);
  }

  .dock-sites-slot {
    flex: 1;
    min-width: 0;
  }

  /* The rail stacks the same three parts it does at full width. */
  .dock[data-compact="true"] {
    align-items: center;
    gap: 8px;
    padding-block-end: 8px;
  }

  .dock[data-compact="true"] .dock-base {
    flex-direction: column;
    gap: 8px;
  }

  .dock[data-compact="true"] .dock-rule {
    width: 22px;
    height: 1px;
  }

  /* Folded (T-825): no height or margin is animated; the dock is bottom-anchored,
     so what stays does not move. */
  .dock[data-folded] .dock-pins,
  .dock[data-folded] .dock-sites-slot > :global(*) {
    display: none;
  }

  /* The kept sites are a step of the rail themselves, so with none the rule
     stands one gap below what is above the dock, as the profile stands one
     below the rule. */
  .dock[data-compact="true"] .dock-sites-slot {
    display: contents;
  }
</style>
