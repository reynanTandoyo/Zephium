<script lang="ts">
  import { Copy01Icon, Cancel01Icon, Tick02Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { qrSvgPath } from "$shared/lib/qr";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";

  /** The QR card body: a title, the code for one page address, its host and
   *  Copy link. It knows nothing of where it is shown, so the page dialog and
   *  the floating window (T-1114) can both show it unchanged. */
  let {
    url,
    onclose,
  }: {
    /** The page address to encode. Only http and https addresses get a code. */
    url: string;
    /** Asked by the close button. The owner decides what closing means. */
    onclose: () => void;
  } = $props();

  let host = $derived(URL.parse(url)?.host ?? "");
  let qr = $derived(qrSvgPath(url));
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;
  let mounted = true;

  function stopReset() {
    if (copyTimer) clearTimeout(copyTimer);
    copyTimer = null;
  }

  // A new address starts with the label at rest, not at "Copied".
  $effect(() => {
    void url;
    stopReset();
    copied = false;
  });

  // A pending reset dies with the card, so it never writes into a closed one.
  $effect(() => () => {
    mounted = false;
    stopReset();
  });

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(url);
      if (!mounted) return;
      copied = true;
      stopReset();
      copyTimer = setTimeout(() => {
        copied = false;
        copyTimer = null;
      }, 1500);
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  }
</script>

<div class="qr-card">
  <header class="qr-head">
    <h2 id="page-qr-title">{m.page_qr_title()}</h2>
    <IconButton
      icon={Cancel01Icon}
      size={14}
      buttonSize={26}
      label={m.panel_close()}
      onclick={onclose}
    />
  </header>
  <div class="qr-slot">
    {#if qr}
      <div class="qr-frame">
        <svg
          class="qr-svg"
          viewBox={`-4 -4 ${qr.size + 8} ${qr.size + 8}`}
          role="img"
          aria-label={m.page_qr_title()}
          shape-rendering="crispEdges"
        >
          <rect x="-4" y="-4" width={qr.size + 8} height={qr.size + 8} fill="#ffffff" />
          <path d={qr.path} fill="#000000" />
        </svg>
      </div>
    {:else}
      <p class="qr-error" role="status">{m.page_qr_too_long()}</p>
    {/if}
  </div>
  <p class="qr-host" title={host}>{host}</p>
  <footer class="qr-actions">
    <Button variant="secondary" size="compact" onclick={() => void copyLink()}>
      <Icon icon={copied ? Tick02Icon : Copy01Icon} size={14} />
      <!-- Both labels share one cell, so the longer one sets the width and
           the swap moves nothing (DEC-022). -->
      <span class="copy-label">
        <span class:label-off={copied}>{m.native_copy_link()}</span>
        <span class:label-off={!copied}>{m.page_qr_copied()}</span>
      </span>
    </Button>
  </footer>
</div>

<style>
  .qr-card {
    box-sizing: border-box;
    inline-size: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding: 14px 16px 16px;
  }

  .qr-head {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 8px;
    inline-size: 100%;
  }

  h2 {
    margin: 0;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-body);
    font-weight: 600;
  }

  /* One fixed slot for the code or the refusal, so neither changes the card. */
  .qr-slot {
    box-sizing: border-box;
    display: grid;
    place-items: center;
    inline-size: 100%;
    block-size: 200px;
  }

  .qr-frame {
    box-sizing: border-box;
    padding: 8px;
    border-radius: var(--radius-control);
    background: var(--color-surface);
    box-shadow: inset 0 0 0 1px var(--color-border);
  }

  .qr-svg {
    display: block;
    inline-size: 184px;
    block-size: 184px;
  }

  .qr-host {
    margin: 0;
    max-inline-size: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .qr-error {
    margin: 0;
    padding-inline: 12px;
    color: var(--color-muted);
    font-size: var(--text-label);
    text-align: center;
  }

  .qr-actions {
    display: flex;
    justify-content: center;
    inline-size: 100%;
  }

  .copy-label {
    display: grid;
  }

  .copy-label > span {
    grid-area: 1 / 1;
    white-space: nowrap;
  }

  /* Not 'hidden': the global utility of that name removes the element and
     the button would shrink when the label swaps. */
  .label-off {
    visibility: hidden;
  }
</style>
