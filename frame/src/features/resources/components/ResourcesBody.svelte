<!--
  Zephium's use of this computer, styled after the Time panel (T-944):
  a headline memory total with CPU/GPU on one quiet line, a live memory bar
  chart over the last minute, and small-caps sections (Zephium, Tabs) with
  full untruncated names, memory values, secondary CPU text and share bars.
  The side panel and full page share this body; container geometry stays
  constant across samples (DEC-022). It measures only while mounted.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import {
    ComputerActivityIcon,
    CpuIcon,
    Globe02Icon,
    GpuIcon,
    LockIcon,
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
  import Bars from "$shared/ui/data/Bars";
  import FavIcon from "$shared/ui/FavIcon";
  import Icon from "$shared/ui/Icon";
  import { byMemory, formatBytes, formatPercent } from "../lib/format";
  import { history, release, retain, status, view } from "../lib/resources.svelte";

  let { wide = false }: { wide?: boolean } = $props();

  const CHART_SLOTS = 30;

  onMount(() => {
    retain();
    return release;
  });

  const open = $derived(tabs.tabs());
  const allGroups = $derived(view()?.groups ?? []);
  const zephiumGroups = $derived(byMemory(allGroups.filter((g) => g.kind !== "tab")));
  const tabGroups = $derived(byMemory(allGroups.filter((g) => g.kind === "tab")));
  const total = $derived(view()?.total ?? null);
  const totalMemory = $derived(total?.memory_bytes ?? 0);

  const chartValues = $derived.by(() => {
    const recent = history().slice(-CHART_SLOTS);
    const pad = Math.max(0, CHART_SLOTS - recent.length);
    return [...Array<number>(pad).fill(0), ...recent];
  });
  const chartLive = $derived(history().length > 0 ? CHART_SLOTS - 1 : undefined);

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

  function helpOf(group: ResourceGroupView): string | null {
    return group.kind === "interface" ? m.resources_group_interface_help() : null;
  }

  const tabOf = (group: ResourceGroupView) =>
    group.kind === "tab" ? open.find((tab) => tab.id === group.tab_id) : undefined;
  const markOf = (group: ResourceGroupView) => {
    const tab = tabOf(group);
    return tab ? favicons.mark(tab.icon, tab.url) : null;
  };
  const keyOf = (group: ResourceGroupView) => `${group.kind}:${group.tab_id ?? ""}`;
  const shareOf = (bytes: number | null) =>
    totalMemory > 0 && bytes !== null ? Math.min(1, Math.max(0, bytes / totalMemory)) : 0;

  const message = $derived(
    status() === "unsupported"
      ? m.resources_unsupported()
      : status() === "failed" && allGroups.length === 0
        ? m.resources_failed()
        : null,
  );
</script>

{#snippet groupList(groups: ResourceGroupView[])}
  <ul class="rows">
    {#each groups as group (keyOf(group))}
      {@const mark = markOf(group)}
      {@const help = helpOf(group)}
      <li class="row">
        <span class="glyph" aria-hidden="true">
          {#if group.kind === "tab"}
            <FavIcon
              image={mark?.image ?? null}
              tone={mark?.tone}
              size={16}
              lit
              fallback={Globe02Icon}
            />
          {:else}
            <Icon icon={GLYPHS[group.kind] ?? CpuIcon} size={16} />
          {/if}
        </span>
        <span class="label">
          <span class="name">{nameOf(group)}</span>
          {#if help}
            <span class="help">{help}</span>
          {/if}
        </span>
        <span class="metrics">
          <span class="memory">{formatBytes(group.usage.memory_bytes)}</span>
          <span class="secondary">
            {m.resources_cpu()}
            {formatPercent(
              group.usage.cpu_percent,
            )}{#if wide && group.usage.gpu_percent !== null}<span class="dot" aria-hidden="true"
                >·</span
              >{m.resources_gpu()}
              {formatPercent(group.usage.gpu_percent)}{/if}{#if wide}<span
                class="dot"
                aria-hidden="true">·</span
              >{group.processes}{/if}
          </span>
        </span>
        <span class="meter" aria-hidden="true">
          <span class="fill" style:transform={`scaleX(${shareOf(group.usage.memory_bytes)})`}
          ></span>
        </span>
      </li>
    {/each}
  </ul>
{/snippet}

<div class="body" data-wide={wide}>
  <section class="overview" aria-live="polite">
    <p class="total">{formatBytes(total?.memory_bytes ?? null)}</p>
    <p class="sub">{m.resources_used_by_zephium()}</p>
    <p class="quiet-line">
      <span>{m.resources_cpu()} {formatPercent(total?.cpu_percent ?? null)}</span>
      {#if total?.gpu_percent !== null && total?.gpu_percent !== undefined}
        <span class="dot" aria-hidden="true">·</span>
        <span>{m.resources_gpu()} {formatPercent(total.gpu_percent)}</span>
      {/if}
      {#if total?.gpu_memory_bytes !== null && total?.gpu_memory_bytes !== undefined}
        <span class="dot" aria-hidden="true">·</span>
        <span>{m.resources_gpu_memory()} {formatBytes(total.gpu_memory_bytes)}</span>
      {/if}
    </p>
  </section>

  <div class="chart">
    <Bars
      values={chartValues}
      live={chartLive}
      height={64}
      axis={false}
      label={m.resources_chart_memory()}
      describe={(index) => `${CHART_SLOTS - index}s`}
      format={(value) => formatBytes(value)}
    />
  </div>

  <div class="scroll">
    {#if message}
      <p class="note" role="status">{message}</p>
    {:else if allGroups.length === 0}
      <p class="note" role="status">{m.tool_resources_empty()}</p>
    {:else}
      {#if zephiumGroups.length > 0}
        <section class="group-section" aria-label={m.resources_section_zephium()}>
          <h3>{m.resources_section_zephium()}</h3>
          {@render groupList(zephiumGroups)}
        </section>
      {/if}
      {#if tabGroups.length > 0}
        <section class="group-section" aria-label={m.resources_section_tabs()}>
          <h3>{m.resources_section_tabs()}</h3>
          {@render groupList(tabGroups)}
        </section>
      {/if}
    {/if}
  </div>

  <p class="local"><Icon icon={LockIcon} size={11} />{m.resources_footer_local()}</p>
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    box-sizing: border-box;
    block-size: 100%;
    min-block-size: 0;
    padding: 6px 12px 16px;
  }

  .body[data-wide="true"] {
    max-inline-size: 840px;
    inline-size: 100%;
    margin-inline: auto;
    padding-inline: clamp(16px, 4vw, 48px);
  }

  .overview {
    display: grid;
    flex: none;
    gap: 2px;
    padding-inline: 2px;
  }

  .total {
    margin: 0;
    font-size: 32px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.025em;
    line-height: 1.15;
    color: var(--color-text);
  }

  .sub {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .quiet-line {
    margin: 4px 0 0;
    min-block-size: 18px;
    color: var(--color-faint);
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
  }

  .dot {
    margin-inline: 6px;
    color: var(--color-faint);
  }

  .chart {
    flex: none;
  }

  .scroll {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 18px;
    min-block-size: 0;
    overflow-y: auto;
    scrollbar-gutter: stable;
  }

  .group-section {
    display: grid;
    gap: 4px;
  }

  h3 {
    margin: 0;
    padding-inline: 10px;
    color: var(--color-faint);
    font-size: var(--text-caption);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .rows {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-rows: auto auto;
    align-items: start;
    gap: 6px 10px;
    padding: 8px 10px 9px;
    border-radius: var(--radius-row);
    color: var(--color-text);
  }

  .glyph {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 16px;
    block-size: 18px;
    color: var(--color-muted);
  }

  .label {
    display: grid;
    gap: 2px;
    min-inline-size: 0;
  }

  .name {
    font-size: var(--text-body);
    font-weight: 500;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }

  .help {
    color: var(--color-faint);
    font-size: var(--text-caption);
    line-height: 1.3;
  }

  .metrics {
    display: grid;
    justify-items: end;
    gap: 1px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .memory {
    color: var(--color-text);
    font-size: var(--text-label);
    font-weight: 500;
  }

  .secondary {
    color: var(--color-faint);
    font-size: var(--text-caption);
  }

  .meter {
    grid-column: 2 / -1;
    block-size: 3px;
    overflow: hidden;
    border-radius: var(--radius-capsule);
    background: var(--color-fill);
  }

  .fill {
    display: block;
    block-size: 100%;
    border-radius: inherit;
    background: color-mix(in srgb, var(--color-text) 46%, transparent);
    transform-origin: left center;
    transition: transform var(--motion-page) var(--ease-emphasized);
  }

  :global([dir="rtl"]) .fill {
    transform-origin: right center;
  }

  .note {
    margin: 0;
    padding: 12px 10px;
    font-size: var(--text-label);
    color: var(--color-muted);
  }

  .local {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 5px;
    margin: 0;
    color: var(--color-faint);
    font-size: var(--text-caption);
  }

  @media (prefers-reduced-motion: reduce) {
    .fill {
      transition: none;
    }
  }

  :global(:root[data-reduce-motion="true"]) .fill {
    transition: none;
  }
</style>
