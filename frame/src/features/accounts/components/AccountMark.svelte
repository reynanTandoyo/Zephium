<!--
  The provider mark of an account row (T-1523): the brand's own colours for
  Google and Microsoft, a mail or calendar glyph for a password account or a
  subscription. An account colour, when given, is a dot at the mark's bottom
  inline-end corner; the dot is absolutely placed, so the mark never changes size.
-->
<script lang="ts">
  import { Calendar01Icon, Mail01Icon } from "@hugeicons/core-free-icons";
  import type { EntryKind } from "$domain/accounts";
  import Icon from "$shared/ui/Icon";

  let {
    kind,
    colour,
  }: {
    kind: EntryKind;
    /** The account's own colour, shown as a dot on the mark. */
    colour?: string;
  } = $props();
</script>

<span class="mark" data-kind={kind} aria-hidden="true">
  {#if kind === "google"}
    <svg viewBox="0 0 24 24" width="20" height="20" focusable="false">
      <path
        fill="#4285F4"
        d="M21.8 12.23c0-.68-.06-1.36-.18-2.02H12v3.83h5.5a4.7 4.7 0 0 1-2.04 3.08v2.56h3.3c1.93-1.78 3.04-4.4 3.04-7.45Z"
      />
      <path
        fill="#34A853"
        d="M12 22c2.76 0 5.08-.91 6.77-2.47l-3.3-2.56c-.92.62-2.09.98-3.47.98-2.67 0-4.93-1.8-5.74-4.22H2.85v2.64A10.22 10.22 0 0 0 12 22Z"
      />
      <path
        fill="#FBBC05"
        d="M6.26 13.73a6.14 6.14 0 0 1 0-3.46V7.63H2.85a10.22 10.22 0 0 0 0 8.74l3.41-2.64Z"
      />
      <path
        fill="#EA4335"
        d="M12 6.05c1.5 0 2.85.52 3.91 1.53l2.93-2.93C17.07 2.99 14.76 2 12 2a10.22 10.22 0 0 0-9.15 5.63l3.41 2.64C7.07 7.85 9.33 6.05 12 6.05Z"
      />
    </svg>
  {:else if kind === "microsoft"}
    <svg viewBox="0 0 24 24" width="18" height="18" focusable="false">
      <rect x="2" y="2" width="9.2" height="9.2" fill="#F25022" />
      <rect x="12.8" y="2" width="9.2" height="9.2" fill="#7FBA00" />
      <rect x="2" y="12.8" width="9.2" height="9.2" fill="#00A4EF" />
      <rect x="12.8" y="12.8" width="9.2" height="9.2" fill="#FFB900" />
    </svg>
  {:else if kind === "imap"}
    <Icon icon={Mail01Icon} size={18} />
  {:else}
    <Icon icon={Calendar01Icon} size={18} />
  {/if}
  {#if colour}
    <span class="dot" style:background={colour}></span>
  {/if}
</span>

<style>
  .mark {
    position: relative;
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: 32px;
    block-size: 32px;
    border-radius: 999px;
    background: var(--color-fill);
    color: var(--color-text);
  }

  .dot {
    position: absolute;
    inset-block-end: -2px;
    inset-inline-end: -2px;
    inline-size: 10px;
    block-size: 10px;
    border-radius: 999px;
  }
</style>
