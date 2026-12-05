<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import { onMount } from "svelte";
  import { blocker, protection } from "$domain/blocker";
  import type { BlockedKindView, ProtectionSummaryView } from "$shared/ipc/bindings";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import Button from "$shared/ui/Button";

  let {
    summary: summaryProp,
    onAllowSite,
    onRefresh,
  }: {
    summary?: ProtectionSummaryView;
    onAllowSite?: (site: string) => void | Promise<void>;
    onRefresh?: () => void | Promise<void>;
  } = $props();

  let status = $derived(blocker.status());
  let siteContext = $derived(status.site?.context ?? null);
  let activeSite = $derived(summaryProp?.site ?? siteContext?.site ?? null);
  let summary = $derived(summaryProp ?? protection.snapshot());
  let items = $derived(summary.page_items.length > 0 ? summary.page_items : summary.recent_items);
  let paused = $derived(summary.paused || status.site?.paused === true);

  onMount(() => {
    if (!summaryProp) {
      void protection.refresh(siteContext?.site ?? null);
    }
  });

  function kindLabel(kind: BlockedKindView): string {
    switch (kind) {
      case "ad":
        return m.protection_view_ads();
      case "tracker":
        return m.protection_view_trackers();
      case "script":
        return m.protection_view_scripts();
      case "element":
        return m.protection_view_elements();
    }
  }

  async function handleRefresh() {
    if (onRefresh) {
      await onRefresh();
    } else {
      await protection.refresh(activeSite);
    }
  }

  async function handleAllowSite() {
    if (!activeSite) return;
    if (onAllowSite) {
      await onAllowSite(activeSite);
    }
  }
</script>

<SettingsGroup title={m.protection_view_title()} description={m.protection_view_lead()}>
  <div class="pv-wrap">
    <div class="pv-header">
      <div class="pv-stats" role="group" aria-label={m.protection_view_total()}>
        <div class="pv-stat">
          <span class="pv-num">{summary.total_counts.total}</span>
          <span class="pv-label">{m.protection_view_total()}</span>
        </div>
        <div class="pv-stat">
          <span class="pv-num">{summary.total_counts.ads}</span>
          <span class="pv-label">{m.protection_view_ads()}</span>
        </div>
        <div class="pv-stat">
          <span class="pv-num">{summary.total_counts.trackers}</span>
          <span class="pv-label">{m.protection_view_trackers()}</span>
        </div>
        <div class="pv-stat">
          <span class="pv-num">{summary.total_counts.scripts}</span>
          <span class="pv-label">{m.protection_view_scripts()}</span>
        </div>
        <div class="pv-stat">
          <span class="pv-num">{summary.total_counts.elements}</span>
          <span class="pv-label">{m.protection_view_elements()}</span>
        </div>
      </div>
      <div class="pv-actions">
        {#if activeSite}
          <Button disabled={paused} onclick={() => void handleAllowSite()}>
            {paused ? m.protection_view_allowed_site() : m.protection_view_allow_site()}
          </Button>
        {/if}
        <Button disabled={protection.isLoading()} onclick={() => void handleRefresh()}>
          {m.protection_view_refresh()}
        </Button>
      </div>
    </div>

    {#if items.length === 0}
      <p class="pv-empty">{m.protection_view_empty()}</p>
    {:else}
      <ul class="pv-list">
        {#each items as item (`${item.domain}:${item.kind}:${item.source_list}`)}
          <li class="pv-row">
            <div class="pv-main">
              <span class="pv-domain">{item.domain}</span>
              <span class="pv-meta">
                {kindLabel(item.kind)} · {m.protection_view_source()}: {item.source_list}
                {#if item.rule}
                  · <code>{item.rule}</code>
                {/if}
              </span>
            </div>
            <span class="pv-count">{item.count}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</SettingsGroup>

<style>
  .pv-wrap {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 18px 16px;
  }

  .pv-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .pv-stats {
    flex: 1 1 360px;
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 12px;
    min-width: 0;
  }

  @container (max-width: 520px) {
    .pv-stats {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  .pv-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    min-block-size: 44px;
  }

  .pv-num {
    color: var(--color-ink);
    font-size: var(--text-title);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: 1.25;
  }

  .pv-label {
    color: var(--color-muted);
    font-size: var(--text-caption);
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    overflow-wrap: break-word;
  }

  .pv-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .pv-empty {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-body);
  }

  .pv-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .pv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 10px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
  }

  .pv-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .pv-domain {
    color: var(--color-ink);
    font-size: var(--text-body);
    font-weight: 500;
    overflow-wrap: anywhere;
  }

  .pv-meta {
    color: var(--color-muted);
    font-size: var(--text-caption);
    overflow-wrap: anywhere;
  }

  .pv-count {
    color: var(--color-muted);
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
  }
</style>
