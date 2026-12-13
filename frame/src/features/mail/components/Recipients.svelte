<!--
  One recipient line of a message in the conversation (T-799): a label and
  the people by name, the full address on hover. A long list shows its first
  names and "and N more", which shows them all; on paper every address is
  written out.
-->
<script lang="ts">
  import { displayName, formatAddresses } from "$domain/mail";
  import type { MailAddressV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";

  let {
    label,
    addresses,
    limit = 3,
  }: {
    label: string;
    addresses: readonly MailAddressV1[];
    /** Names shown before "and N more". */
    limit?: number;
  } = $props();

  let all = $state(false);
  /** "and 1 more" says less than the one name it hides. */
  const folds = $derived(addresses.length > limit + 1);
  const shown = $derived(folds && !all ? addresses.slice(0, limit) : addresses);
  // Svelte trims a space written at the end of an element, so the separator
  // comes from here to keep its space: "Ann, Bob", not "Ann,Bob".
  const separator = ", ";
</script>

<dt>{label}</dt>
<dd>
  <span class="names" data-print-skip>
    {#each shown as address, at (at)}<span class="person" title={formatAddresses([address])}
        >{displayName(address)}</span
      >{#if at < shown.length - 1}<span class="comma">{separator}</span>{/if}{/each}
    {#if folds}
      <button type="button" class="more" aria-expanded={all} onclick={() => (all = !all)}
        >{all
          ? m.mail_recipients_fewer()
          : m.mail_recipients_more({ count: addresses.length - limit })}</button
      >
    {/if}
  </span>
  <span class="print-all">{formatAddresses(addresses)}</span>
</dd>

<style>
  dt {
    color: var(--color-faint);
  }

  dd {
    margin: 0;
    min-inline-size: 0;
    overflow-wrap: anywhere;
  }

  .person {
    color: var(--color-label-secondary, var(--color-text));
  }

  .comma {
    color: var(--color-faint);
  }

  .more {
    margin-inline-start: 6px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-capsule);
    background: var(--color-fill);
    color: var(--color-muted);
    font: inherit;
    line-height: 1.5;
    white-space: nowrap;
    cursor: pointer;
  }

  .more:hover {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .more:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  /* On screen the names; on paper (lib/print.ts drops the names) every address. */
  .print-all {
    display: none;
  }

  @media print {
    .print-all {
      display: inline;
    }
  }
</style>
