<script lang="ts">
  import type { Snippet } from "svelte";
  import Add01Icon from "@hugeicons/core-free-icons/Add01Icon";
  import Icon from "$shared/ui/Icon";
  import Menu, { type MenuEntry } from "$shared/ui/Menu";
  import * as m from "$shared/i18n/messages";

  let {
    offered,
    onpick,
    addLabel = m.settings_passwords_add(),
    trigger: customTrigger,
  }: {
    offered: ReadonlyArray<{ id: string; name: string }>;
    onpick: (id: string) => void;
    addLabel?: string;
    trigger?: Snippet;
  } = $props();

  let entries = $derived<MenuEntry[]>(
    offered.map((manager) => ({
      kind: "item",
      id: manager.id,
      label: manager.name,
    })),
  );
  let empty = $derived(offered.length === 0);
</script>

{#snippet defaultTrigger()}
  <span class="pm-add-plus" aria-hidden="true">
    <Icon icon={Add01Icon} size={22} />
  </span>
  <span class="pm-add-label">{addLabel}</span>
{/snippet}

{#if empty}
  <button type="button" class="pm-add-card" aria-label={addLabel} disabled>
    {#if customTrigger}
      {@render customTrigger()}
    {:else}
      {@render defaultTrigger()}
    {/if}
  </button>
{:else}
  <Menu label={addLabel} {entries} triggerClass="pm-add-card" onselect={(id) => onpick(id)}>
    {#snippet trigger()}
      {#if customTrigger}
        {@render customTrigger()}
      {:else}
        {@render defaultTrigger()}
      {/if}
    {/snippet}
  </Menu>
{/if}

<style>
  :global(.pm-add-card) {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 168px;
    height: 184px;
    padding: 12px;
    border: 1px dashed var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-surface);
    color: var(--color-muted);
    font: inherit;
    cursor: default;
    transition:
      color var(--motion-fast) var(--ease-out),
      border-color var(--motion-fast) var(--ease-out),
      background var(--motion-fast) var(--ease-out);
  }

  :global(.pm-add-card:hover:not(:disabled)) {
    color: var(--color-text);
    background: var(--color-fill);
  }

  :global(.pm-add-card:focus-visible) {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  :global(.pm-add-card:disabled) {
    opacity: 0.45;
  }

  .pm-add-plus {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--color-fill);
  }

  .pm-add-label {
    display: -webkit-box;
    max-width: 100%;
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 500;
    line-height: 1.3;
    text-align: center;
    text-overflow: ellipsis;
    overflow-wrap: anywhere;
    line-clamp: 3;
    -webkit-line-clamp: 3;
    -webkit-box-orient: vertical;
  }

  @media (prefers-reduced-motion: reduce) {
    :global(.pm-add-card) {
      transition: none;
    }
  }
</style>
