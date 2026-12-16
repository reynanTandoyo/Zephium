<script lang="ts">
  import { holdChromeModal } from "$domain/surface";
  import { qrRequest } from "../lib/qr-request.svelte";
  import PageQrCard from "./PageQrCard.svelte";

  let dialog = $state<HTMLDialogElement>();
  let target = $derived(qrRequest.current());

  // Pages leave the screen while it is open, or they would cover it (T-969, as SettingsDialog).
  $effect(() => {
    if (target) return holdChromeModal();
  });

  $effect(() => {
    const el = dialog;
    if (!el) return;
    if (target) {
      if (!el.open) el.showModal();
    } else if (el.open) {
      el.close();
    }
  });

  function close() {
    qrRequest.close();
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
    <PageQrCard url={target.url} onclose={close} />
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
</style>
