<script lang="ts">
  import { Copy01Icon, Cancel01Icon, Tick02Icon } from "@hugeicons/core-free-icons";
  import { holdChromeModal } from "$domain/surface";
  import * as m from "$shared/i18n/messages";
  import { qrSvgPath } from "$shared/lib/qr";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import { qrRequest } from "../lib/qr-request.svelte";

  let dialog = $state<HTMLDialogElement>();
  let target = $derived(qrRequest.current());
  let qr = $derived(target ? qrSvgPath(target.url) : null);
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  // Pages leave the screen while it is open, or they would cover it (T-969, as SettingsDialog).
  $effect(() => {
    if (target) return holdChromeModal();
  });

  $effect(() => {
    const el = dialog;
    if (!el) return;
    if (target) {
      copied = false;
      if (!el.open) el.showModal();
    } else if (el.open) {
      el.close();
    }
  });

  function close() {
    if (copyTimer) {
      clearTimeout(copyTimer);
      copyTimer = null;
    }
    copied = false;
    qrRequest.close();
  }

  async function copyLink() {
    if (!target) return;
    try {
      await navigator.clipboard.writeText(target.url);
      copied = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copied = false;
        copyTimer = null;
      }, 1500);
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  }
</script>

<dialog
  bind:this={dialog}
  class="qr-dialog"
  aria-labelledby="page-qr-title"
  onclose={close}
  onclick={(event) => {
    if (event.target === dialog) close();
  }}
>
  {#if target}
    <div class="qr-card">
      <header class="qr-head">
        <h2 id="page-qr-title">{m.page_qr_title()}</h2>
        <IconButton
          icon={Cancel01Icon}
          size={14}
          buttonSize={26}
          label={m.panel_close()}
          onclick={close}
        />
      </header>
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
      <p class="qr-host" title={target.host}>{target.host}</p>
      <footer class="qr-actions">
        <Button variant="secondary" size="compact" onclick={() => void copyLink()}>
          <Icon icon={copied ? Tick02Icon : Copy01Icon} size={14} />
          <span>{copied ? m.page_qr_copied() : m.native_copy_link()}</span>
        </Button>
      </footer>
    </div>
  {/if}
</dialog>

<style>
  .qr-dialog {
    box-sizing: border-box;
    padding: 0;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-card);
    background: var(--color-surface);
    color: var(--color-text);
    box-shadow: var(--shadow-menu);
    max-inline-size: 280px;
    inline-size: calc(100vw - 32px);
  }

  .qr-dialog::backdrop {
    background: var(--color-scrim);
  }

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

  .qr-frame {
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
    margin: 12px 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    text-align: center;
  }

  .qr-actions {
    display: flex;
    justify-content: center;
    inline-size: 100%;
  }
</style>
