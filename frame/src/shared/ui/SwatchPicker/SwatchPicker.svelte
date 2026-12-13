<script lang="ts">
  import * as m from "$shared/i18n/messages";
  import Disclosure from "$shared/ui/Disclosure";
  import SwatchGrid from "./SwatchGrid.svelte";

  type Refusal = "invalid" | "duplicate" | "full" | "failed";

  let {
    colours,
    value,
    label,
    onpick,
    onadd,
  }: {
    colours: { hex: string; name: string }[];
    value: string;
    label: string;
    onpick: (hex: string) => void;
    onadd?: (hex: string, name: string) => Promise<Refusal | null>;
  } = $props();

  const named = $derived(
    colours.find((entry) => entry.hex.toLowerCase() === value.toLowerCase())?.name ??
      m.swatch_custom_current({ hex: value }),
  );
</script>

<Disclosure {label} triggerClass="swatch-trigger" panelClass="swatch-panel">
  {#snippet trigger()}
    <span class="dot" style:background={value}></span>
    <span class="current">{named}</span>
  {/snippet}
  <SwatchGrid {colours} {value} {label} {onpick} {onadd} />
</Disclosure>

<style>
  :global(.swatch-trigger) {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    min-inline-size: 0;
    block-size: var(--field-height);
    padding-inline: 10px 12px;
    border: 0;
    border-radius: var(--radius-control);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
    cursor: default;
    transition: box-shadow var(--motion-instant) var(--ease-smooth);
  }

  :global(.swatch-trigger:focus-visible) {
    outline: none;
    box-shadow: var(--shadow-field-focus);
  }

  .dot {
    flex: none;
    inline-size: 14px;
    block-size: 14px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--color-text) 16%, transparent);
  }

  .current {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(.swatch-panel) {
    inline-size: max-content;
  }
</style>
