<!--
  One account row (T-1523), the same in Settings > Accounts, Mailboxes and
  Calendars: a provider mark, the address and a line of meta, an optional badge
  and an optional aside (such as a button) that keeps its own clicks. The whole
  row is one button that selects the account; the aside and the leading part sit
  above that button. With `expanded` the row shows a chevron that turns with it.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { ArrowDown01Icon, ArrowRight01Icon } from "@hugeicons/core-free-icons";
  import type { EntryKind } from "$domain/accounts";
  import Icon from "$shared/ui/Icon";
  import AccountMark from "./AccountMark.svelte";

  let {
    kind,
    title,
    meta,
    colour,
    expanded,
    controls,
    disabled = false,
    heading = false,
    onselect,
    leading,
    badge,
    aside,
  }: {
    kind: EntryKind;
    title: string;
    meta: string;
    /** The account's own colour, shown as a dot on its mark. */
    colour?: string;
    /** Given for a row that opens a panel: whether that panel is open. */
    expanded?: boolean;
    /** The id of the panel that `expanded` shows. */
    controls?: string;
    disabled?: boolean;
    /** Wrap the title in an h3, for a list whose rows are headings. */
    heading?: boolean;
    onselect: () => void;
    leading?: Snippet;
    badge?: Snippet;
    aside?: Snippet;
  } = $props();
</script>

<div class="account-row header">
  {#if leading}
    <div class="leading">{@render leading()}</div>
  {/if}
  <svelte:element this={heading ? "h3" : "span"} class="title">
    <button
      type="button"
      class="row-button toggle"
      aria-expanded={expanded}
      aria-controls={controls}
      {disabled}
      onclick={onselect}
    >
      <AccountMark {kind} {colour} />
      <span class="who">
        <strong>{title}</strong>
        <span class="meta">{meta}</span>
      </span>
      {#if badge}
        <span class="badge">{@render badge()}</span>
      {/if}
    </button>
  </svelte:element>
  {#if aside}
    <div class="aside">{@render aside()}</div>
  {/if}
  <span class="chevron" class:collapsed={expanded === false} aria-hidden="true">
    {#if expanded === undefined}
      <Icon icon={ArrowRight01Icon} size={16} />
    {:else}
      <Icon icon={ArrowDown01Icon} size={16} />
    {/if}
  </span>
</div>

<style>
  .account-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    min-block-size: 56px;
    padding: 8px 12px;
    border-radius: var(--radius-row);
    color: var(--color-text);
    transition: background-color var(--motion-fast) var(--ease-out);
  }

  .account-row:has(.row-button:focus-visible) {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .account-row:has(.row-button:hover:not(:disabled)) {
    background: var(--color-fill);
  }

  .title {
    flex: 1;
    min-inline-size: 0;
    margin: 0;
    font: inherit;
  }

  .row-button {
    display: flex;
    align-items: center;
    gap: 12px;
    inline-size: 100%;
    box-sizing: border-box;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  /* The button's own ring is drawn by the row. */
  .row-button:focus-visible {
    outline: none;
  }

  /* Covers the whole row, padding included, so a click anywhere selects it. */
  .toggle::after {
    content: "";
    position: absolute;
    inset: 0;
  }

  .toggle:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .leading,
  .aside {
    position: relative;
    z-index: 1;
    display: flex;
    flex: none;
    align-items: center;
  }

  .badge {
    display: inline-flex;
    flex: none;
    align-items: center;
  }

  .who {
    display: grid;
    flex: 1 1 0;
    min-inline-size: 0;
  }

  strong {
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chevron {
    display: inline-flex;
    flex: none;
    color: var(--color-muted);
    pointer-events: none;
    transition: transform var(--motion-fast) var(--ease-out);
  }

  .chevron.collapsed {
    transform: rotate(-90deg);
  }

  .chevron.collapsed:dir(rtl) {
    transform: rotate(90deg);
  }

  @media (prefers-reduced-motion: reduce) {
    .account-row,
    .chevron {
      transition: none;
    }
  }
</style>
