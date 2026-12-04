<script lang="ts">
  import * as m from "$shared/i18n/messages";

  export type PdfTabItem = {
    id: string;
    title: string;
    active: boolean;
  };

  let {
    tabs,
    compact = false,
    collapsed = $bindable(false),
    onSelect = () => {},
    onClose = () => {},
  }: {
    tabs: readonly PdfTabItem[];
    compact?: boolean;
    collapsed?: boolean;
    onSelect?: (id: string) => void;
    onClose?: (id: string) => void;
  } = $props();
</script>

{#if tabs.length > 0}
  <section class="pdf-group" class:compact aria-label={m.pdf_group_title()}>
    <button
      type="button"
      class="pdf-group-head"
      aria-expanded={!collapsed}
      onclick={() => (collapsed = !collapsed)}
    >
      <span class="pdf-chevron" aria-hidden="true">{collapsed ? "▸" : "▾"}</span>
      {#if !compact}
        <span class="pdf-group-label">{m.pdf_group_title()}</span>
      {/if}
      <span class="pdf-group-count">{tabs.length}</span>
    </button>

    {#if !collapsed}
      <ul class="pdf-group-list">
        {#each tabs as tab (tab.id)}
          <li class="pdf-tab-row" class:active={tab.active}>
            <button
              type="button"
              class="pdf-tab-select"
              aria-current={tab.active ? "page" : undefined}
              title={tab.title}
              onclick={() => onSelect(tab.id)}
            >
              <span class="pdf-tab-title">{compact ? "PDF" : tab.title}</span>
            </button>
            {#if !compact}
              <button
                type="button"
                class="pdf-tab-close"
                aria-label={`Close ${tab.title}`}
                onclick={() => onClose(tab.id)}
              >
                ×
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .pdf-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    box-sizing: border-box;
  }

  .pdf-group-head {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    font-size: var(--text-caption);
    font-weight: 600;
    cursor: pointer;
    text-align: left;
  }

  .pdf-group-head:hover {
    color: var(--color-ink);
  }

  .pdf-group-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pdf-group-count {
    font-variant-numeric: tabular-nums;
  }

  .pdf-group-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .pdf-tab-row {
    display: flex;
    align-items: center;
    gap: 4px;
    height: 30px;
    padding: 0 6px;
    border-radius: var(--radius-control);
  }

  .pdf-tab-row.active {
    background: var(--color-surface-raised);
  }

  .pdf-tab-select {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--color-ink);
    font-size: var(--text-body);
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pdf-tab-close {
    border: 0;
    background: transparent;
    color: var(--color-muted);
    font-size: var(--text-body);
    cursor: pointer;
    padding: 0 4px;
  }

  .pdf-tab-close:hover {
    color: var(--color-ink);
  }
</style>
