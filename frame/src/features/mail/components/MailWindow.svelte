<!--
  A message, or a message being written, in a window of its own (T-714).
  Mail keeps both in the main window by default; Pop out hands one over. The
  window keeps its own store over the same native Mail, so it follows the
  same accounts and hears the same changes. Closing the composer stores
  unsaved text in Drafts first, as in Mail; a sent message closes the window.
-->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { MailStore } from "$domain/mail";
  import type { MailWindowRequestV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import ComposePane from "./ComposePane.svelte";
  import ReadingPane from "./ReadingPane.svelte";

  let { request, onclose }: { request: MailWindowRequestV1; onclose: () => void } = $props();

  const store = new MailStore();
  let ready = $state(false);

  onMount(() => {
    const handed = untrack(() => request);
    void (async () => {
      await store.loadAccounts();
      if (handed.kind === "compose") store.resumeCompose(handed.compose);
      else void store.openMessage(handed.account, handed.folder, handed.message);
      ready = true;
    })();
    return () => {
      store.closeCompose();
      store.dispose();
    };
  });

  // A message that went out, or was scheduled, leaves nothing to do here.
  $effect(() => {
    if (store.compose?.done) {
      const timer = setTimeout(onclose, 1200);
      return () => clearTimeout(timer);
    }
  });

  function closeCompose() {
    store.closeCompose();
    onclose();
  }

  function discardCompose() {
    store.discardCompose();
    onclose();
  }
</script>

<main class="mail-window" aria-busy={!ready}>
  {#if !ready}
    <p class="note" role="status">{m.mail_loading()}</p>
  {:else if store.compose}
    <ComposePane
      {store}
      compose={store.compose}
      onclose={closeCompose}
      ondiscard={discardCompose}
    />
  {:else if request.kind === "message"}
    <ReadingPane {store} />
  {:else}
    <p class="note">{m.mail_window_empty()}</p>
  {/if}
</main>

<style>
  .mail-window {
    display: flex;
    flex-direction: column;
    block-size: 100%;
    min-block-size: 0;
    background: var(--color-canvas);
    color: var(--color-text);
  }

  .mail-window > :global(*) {
    flex: 1;
    min-block-size: 0;
  }

  .note {
    margin: auto;
    color: var(--color-muted);
  }
</style>
