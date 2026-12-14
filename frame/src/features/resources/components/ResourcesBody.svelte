<!--
  Zephium's use of this computer: totals, then one fixed row per part (the app,
  the window's own views, the engine, graphics, utilities, background pages and
  every tab). The side panel and the full page draw this same body; `wide` adds
  the columns the page has room for. Sizes of every tile, row and numeric column
  are fixed, so the numbers change in place every second and nothing moves
  (DEC-022). It measures only while mounted.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import {
    ComputerActivityIcon,
    CpuIcon,
    Globe02Icon,
    GpuIcon,
    PuzzleIcon,
    ServerStack01Icon,
    SidebarLeftIcon,
    Wifi01Icon,
  } from "@hugeicons/core-free-icons";
  import type { IconSvgElement } from "@hugeicons/svelte";
  import * as m from "$shared/i18n/messages";
  import type { ResourceGroupKind, ResourceGroupView } from "$shared/ipc/bindings";
  import { favicons } from "$domain/favicons";
  import { tabs } from "$domain/tabs";
  import FavIcon from "$shared/ui/FavIcon";
  import Icon from "$shared/ui/Icon";
  import { formatBytes, formatPercent, ordered } from "../lib/format";
  import { release, retain, status, view } from "../lib/resources.svelte";

  let { wide = false }: { wide?: boolean } = $props();

  onMount(() => {
    retain();
    return release;
  });

  const open = $derived(tabs.tabs());
  const rows = $derived(
    ordered(
      view()?.groups ?? [],
      open.map((tab) => tab.id),
    ),
  );
  const total = $derived(view()?.total ?? null);

  const GLYPHS: Record<Exclude<ResourceGroupKind, "tab">, IconSvgElement> = {
    app: ComputerActivityIcon,
    interface: SidebarLeftIcon,
    browser: ServerStack01Icon,
    gpu: GpuIcon,
    utility: Wifi01Icon,
    background: PuzzleIcon,
  };

  function nameOf(group: ResourceGroupView) {
    switch (group.kind) {
      case "app":
        return m.resources_group_app();
      case "interface":
        return m.resources_group_interface();
      case "browser":
        return m.resources_group_browser();
      case "gpu":
        return m.resources_group_gpu();
      case "utility":
        return m.resources_group_utility();
      case "background":
        return m.resources_group_background();
      case "tab":
        return (
          open.find((tab) => tab.id === group.tab_id)?.title ||
          group.title ||
          m.resources_tab_untitled()
        );
    }
  }
  const tabOf = (group: ResourceGroupView) =>
    group.kind === "tab" ? open.find((tab) => tab.id === group.tab_id) : undefined;
  const markOf = (group: ResourceGroupView) => {
    const tab = tabOf(group);
    return tab ? favicons.mark(tab.icon, tab.url) : null;
  };
  const keyOf = (group: ResourceGroupView) => `${group.kind}:${group.tab_id ?? ""}`;

  const tiles = $derived([
    { label: m.resources_cpu(), value: formatPercent(total?.cpu_percent ?? null) },
    { label: m.resources_memory(), value: formatBytes(total?.memory_bytes ?? null) },
    { label: m.resources_gpu(), value: formatPercent(total?.gpu_percent ?? null) },
    { label: m.resources_gpu_memory(), value: formatBytes(total?.gpu_memory_bytes ?? null) },
  ]);
  const message = $derived(
    status() === "unsupported"
      ? m.resources_unsupported()
      : status() === "failed" && rows.length === 0
        ? m.resources_failed()
        : null,
  );
</script>

<div class="body" data-wide={wide}>
  <div class="tiles">
    {#each tiles as tile (tile.label)}
      <div class="tile">
        <span class="tile-label">{tile.label}</span>
        <span class="tile-value">{tile.value}</span>
      </div>
    {/each}
  </div>

  <div class="table" role="table" aria-label={m.resources_title()}>
    <div class="line head" role="row">
      <span class="name" role="columnheader">{m.resources_name()}</span>
      <span class="number" role="columnheader">{m.resources_cpu()}</span>
      <span class="number" role="columnheader">{m.resources_memory()}</span>
      {#if wide}
        <span class="number" role="columnheader">{m.resources_gpu()}</span>
        <span class="number" role="columnheader">{m.resources_gpu_memory()}</span>
        <span class="number" role="columnheader">{m.resources_processes()}</span>
      {/if}
    </div>
    <div class="list" role={message || rows.length === 0 ? undefined : "rowgroup"}>
      {#if message}
        <p class="note" role="status">{message}</p>
      {:else if rows.length === 0}
        <p class="note" role="status">{m.tool_resources_empty()}</p>
      {:else}
        {#each rows as group (keyOf(group))}
          {@const mark = markOf(group)}
          <div class="line" role="row">
            <span class="name" role="cell">
              <span class="glyph" aria-hidden="true">
                {#if group.kind === "tab"}
                  <FavIcon
                    image={mark?.image ?? null}
                    tone={mark?.tone}
                    size={16}
                    fallback={Globe02Icon}
                  />
                {:else}
                  <Icon icon={GLYPHS[group.kind] ?? CpuIcon} size={16} />
                {/if}
              </span>
              <span class="title">{nameOf(group)}</span>
            </span>
            <span class="number" role="cell">{formatPercent(group.usage.cpu_percent)}</span>
            <span class="number" role="cell">{formatBytes(group.usage.memory_bytes)}</span>
            {#if wide}
              <span class="number" role="cell">{formatPercent(group.usage.gpu_percent)}</span>
              <span class="number" role="cell">{formatBytes(group.usage.gpu_memory_bytes)}</span>
              <span class="number" role="cell">{group.processes}</span>
            {/if}
          </div>
        {/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .body {
    --row-size: var(--row-sidebar, 36px);
    --cpu-size: 56px;
    --memory-size: 78px;

    display: flex;
    flex-direction: column;
    gap: 12px;
    box-sizing: border-box;
    block-size: 100%;
    min-block-size: 0;
    padding: 4px 12px 12px;
  }

  .body[data-wide="true"] {
    --cpu-size: 72px;
    --memory-size: 96px;

    max-inline-size: 1080px;
    inline-size: 100%;
    margin-inline: auto;
    padding-inline: clamp(16px, 4vw, 48px);
  }

  .tiles {
    display: grid;
    flex: none;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .body[data-wide="true"] .tiles {
    grid-template-columns: repeat(4, minmax(0, 1fr));
  }

  .tile {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    box-sizing: border-box;
    block-size: 60px;
    padding-inline: 12px;
    overflow: hidden;
    border-radius: var(--radius-card);
    background: var(--color-raised);
    box-shadow: var(--shine-top);
  }

  .tile-label {
    font-size: var(--text-caption);
    color: var(--color-muted);
  }

  .tile-value {
    font-size: 18px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    color: var(--color-text);
  }

  .table {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
  }

  .list {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }

  .line {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--cpu-size) var(--memory-size);
    align-items: center;
    column-gap: 8px;
    box-sizing: border-box;
    block-size: var(--row-size);
    padding-inline: 6px;
    font-size: var(--text-body);
    color: var(--color-text);
  }

  .body[data-wide="true"] .line {
    grid-template-columns:
      minmax(0, 1fr) var(--cpu-size) var(--memory-size) var(--cpu-size) var(--memory-size)
      var(--cpu-size);
  }

  .head {
    flex: none;
    block-size: 28px;
    font-size: var(--text-caption);
    color: var(--color-muted);
    border-block-end: 1px solid var(--color-border);
  }

  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-inline-size: 0;
  }

  .glyph {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 16px;
    block-size: 16px;
    color: var(--color-muted);
  }

  .title {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .number {
    overflow: hidden;
    text-align: end;
    text-overflow: clip;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .note {
    margin: 0;
    padding: 12px 6px;
    font-size: var(--text-body);
    color: var(--color-muted);
  }
</style>
