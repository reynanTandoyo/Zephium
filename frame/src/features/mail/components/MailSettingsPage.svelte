<!--
  Mail's settings inside Settings: the same accounts, order, signature,
  aliases, rules and stored-mail controls as Mail's own settings view, on the
  profile's kept Mail store. A refused request (a private window is in front, Mail is
  off, the server is unreachable) shows the same words Mail shows.
-->
<script lang="ts" module>
  import { holdMailStore, keptMailStore, MailStore, releaseMailStore } from "$domain/mail";
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import type { AddedAccounts } from "$domain/account-setup";
  import { tabs } from "$domain/tabs";
  import Button from "$shared/ui/Button";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import { AddAccountForm } from "$features/accounts";
  import MailSettings from "./MailSettings.svelte";

  let { profile }: { profile?: string } = $props();

  // Settings and Mail mode share one store per profile, so opening one after
  // the other reads the accounts once. With no profile the page owns its own.
  const profileId = untrack(() => profile ?? tabs.profile()?.id ?? null);
  const store = profileId === null ? new MailStore() : keptMailStore(profileId);
  let adding = $state(false);

  onMount(() => {
    if (profileId !== null) holdMailStore(profileId);
    void store.start();
    return () => {
      if (profileId === null) store.dispose();
      else releaseMailStore(profileId);
    };
  });

  const showSetup = $derived(adding || store.accounts.length === 0);

  async function added(accounts: AddedAccounts) {
    if (accounts.mail) await store.accountAdded(accounts.mail);
    adding = false;
  }
</script>

<div class="mail-settings">
  {#if store.accountsState !== "idle" && store.accountsState !== "loading" && store.accountsState !== "failed" && !showSetup}
    <MailSettings embedded {store} onadd={() => (adding = true)} />
  {:else}
    <SettingsGroup title={m.mail_settings_title()}>
      <div class="body">
        {#if store.accountsState === "idle" || store.accountsState === "loading"}
          <p class="note" role="status">{m.mail_loading()}</p>
        {:else if store.accountsState === "failed"}
          <div class="note" role="alert">
            <p>{m.mail_page_failed()}</p>
            <Button onclick={() => void store.loadAccounts()}>{m.mail_retry()}</Button>
          </div>
        {:else}
          <AddAccountForm
            embedded
            colourSeed={store.accounts.length}
            options={{
              focus: "mail",
              known: () => store.accounts.map((account) => account.email),
            }}
            onadded={(accounts) => void added(accounts)}
            oncancel={store.accounts.length ? () => (adding = false) : undefined}
          />
        {/if}
      </div>
    </SettingsGroup>
  {/if}
</div>

<style>
  .mail-settings {
    min-block-size: 120px;
    color: var(--color-text);
  }

  .body {
    padding: 14px 16px;
  }

  .note {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-body);
  }
</style>
