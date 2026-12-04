<!--
  Mail's settings inside Settings: the same accounts, order, signature,
  aliases, rules and stored-mail controls as Mail's own settings view, on a
  store of its own. A refused request (a private window is in front, Mail is
  off, the server is unreachable) shows the same words Mail shows.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { MailStore } from "$domain/mail";
  import type { AddedAccounts } from "$domain/account-setup";
  import Button from "$shared/ui/Button";
  import { AddAccountForm } from "$features/accounts";
  import MailSettings from "./MailSettings.svelte";

  const store = new MailStore();
  let adding = $state(false);

  onMount(() => {
    void store.start();
    return () => store.dispose();
  });

  const showSetup = $derived(adding || store.accounts.length === 0);

  async function added(accounts: AddedAccounts) {
    if (accounts.mail) await store.accountAdded(accounts.mail);
    adding = false;
  }
</script>

<div class="mail-settings">
  {#if store.accountsState === "idle" || store.accountsState === "loading"}
    <p class="note" role="status">{m.mail_loading()}</p>
  {:else if store.accountsState === "failed"}
    <div class="note" role="alert">
      <p>{m.mail_page_failed()}</p>
      <Button onclick={() => void store.loadAccounts()}>{m.mail_retry()}</Button>
    </div>
  {:else if showSetup}
    <AddAccountForm
      embedded
      colourSeed={store.accounts.length}
      options={{ focus: "mail" }}
      onadded={(accounts) => void added(accounts)}
      oncancel={store.accounts.length ? () => (adding = false) : undefined}
    />
  {:else}
    <MailSettings embedded {store} onadd={() => (adding = true)} />
  {/if}
</div>

<style>
  .mail-settings {
    min-block-size: 120px;
    color: var(--color-text);
  }

  .note {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-body);
  }
</style>
