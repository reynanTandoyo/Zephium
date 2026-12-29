<!--
  The "add" row that ends an account list (T-1523): the same row as AccountRow,
  a full-width button with a plus where the provider mark is.
-->
<script lang="ts">
  import { Add01Icon } from "@hugeicons/core-free-icons";
  import Icon from "$shared/ui/Icon";

  let {
    label,
    disabled = false,
    onclick,
  }: {
    label: string;
    disabled?: boolean;
    onclick: () => void;
  } = $props();
</script>

<button type="button" class="row-button add-row" {disabled} {onclick}>
  <span class="mark" aria-hidden="true">
    <Icon icon={Add01Icon} size={18} />
  </span>
  <strong>{label}</strong>
</button>

<style>
  .row-button {
    display: flex;
    align-items: center;
    gap: 12px;
    inline-size: 100%;
    box-sizing: border-box;
    min-block-size: 56px;
    margin: 0;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    text-align: start;
    cursor: pointer;
    transition: background-color var(--motion-fast) var(--ease-out);
  }

  .row-button:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .row-button:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .row-button:hover:not(:disabled) {
    background: var(--color-fill);
  }

  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: 32px;
    block-size: 32px;
    border-radius: 999px;
    background: transparent;
    color: var(--color-muted);
  }

  strong {
    min-inline-size: 0;
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @media (prefers-reduced-motion: reduce) {
    .row-button {
      transition: none;
    }
  }
</style>
