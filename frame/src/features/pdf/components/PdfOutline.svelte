<script lang="ts">
  // The PDF's own table of contents (its outline or bookmarks), as a tree of
  // buttons that jump to where each entry leads (T-812).
  import ArrowRight01Icon from "@hugeicons/core-free-icons/ArrowRight01Icon";
  import Icon from "$shared/ui/Icon";
  import * as m from "$shared/i18n/messages";
  import { SvelteSet } from "svelte/reactivity";

  export type OutlineEntry = {
    title: string;
    dest: unknown;
    url: string | null;
    items: OutlineEntry[];
  };

  let {
    entries,
    onselect,
  }: {
    entries: readonly OutlineEntry[];
    onselect: (entry: OutlineEntry) => void;
  } = $props();

  const open = new SvelteSet<OutlineEntry>();
</script>

{#snippet tree(list: readonly OutlineEntry[], depth: number)}
  <ul>
    {#each list as entry, at (at)}
      {@const expanded = open.has(entry)}
      <li>
        <div class="row" style:--depth={depth}>
          {#if entry.items.length > 0}<button
              type="button"
              class="twist"
              class:expanded
              aria-label={expanded ? m.pdf_outline_collapse() : m.pdf_outline_expand()}
              aria-expanded={expanded}
              onclick={() => (expanded ? open.delete(entry) : open.add(entry))}
              ><Icon icon={ArrowRight01Icon} size={12} /></button
            >{:else}<span class="twist" aria-hidden="true"></span>{/if}
          <button type="button" class="entry" title={entry.title} onclick={() => onselect(entry)}
            >{entry.title || "—"}</button
          >
        </div>
        {#if expanded}{@render tree(entry.items, depth + 1)}{/if}
      </li>
    {/each}
  </ul>
{/snippet}

{#if entries.length === 0}
  <p class="empty">{m.pdf_no_outline()}</p>
{:else}
  <nav aria-label={m.pdf_bookmarks()}>{@render tree(entries, 0)}</nav>
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-inline-start: calc(var(--depth) * 12px);
  }

  .twist {
    display: inline-grid;
    flex: none;
    place-items: center;
    inline-size: 20px;
    block-size: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    cursor: pointer;
  }

  .twist :global(svg) {
    transition: transform var(--motion-fast) var(--ease-smooth);
  }

  .twist.expanded :global(svg) {
    transform: rotate(90deg);
  }

  .entry {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    padding: 4px 6px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-text);
    font-size: var(--text-label);
    text-align: start;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .entry:hover,
  .twist:hover {
    background: var(--color-fill-hover);
  }

  .entry:focus-visible,
  .twist:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .empty {
    margin: 0;
    padding: 12px;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  @media (prefers-reduced-motion: reduce) {
    .twist :global(svg) {
      transition: none;
    }
  }
</style>
