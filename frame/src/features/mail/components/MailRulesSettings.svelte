<!--
  Mail's rules on their own Settings page (T-916): the rule list of every
  account, on the profile's kept Mail store, the same one Settings > Mailboxes
  and Mail mode use. Rules belong to an account, so with none there is only a
  note. A refused request shows the same words Mail shows.
-->
<script lang="ts" module>
  import { holdMailStore, keptMailStore, MailStore, releaseMailStore } from "$domain/mail";
</script>

<script lang="ts">
  import { onMount, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { tabs } from "$domain/tabs";
  import Button from "$shared/ui/Button";
  import RuleEditor from "./RuleEditor.svelte";

  let { profile }: { profile?: string } = $props();

  // One store per profile, shared with the other Mail settings and Mail mode.
  // With no profile the page owns its own.
  const profileId = untrack(() => profile ?? tabs.profile()?.id ?? null);
  const store = profileId === null ? new MailStore() : keptMailStore(profileId);

  onMount(() => {
    if (profileId !== null) holdMailStore(profileId);
    void store.start();
    return () => {
      if (profileId === null) store.dispose();
      else releaseMailStore(profileId);
    };
  });
</script>

<div class="mail-rules">
  {#if store.accountsState === "idle" || store.accountsState === "loading"}
    <p class="note" role="status">{m.mail_loading()}</p>
  {:else if store.accountsState === "failed"}
    <div class="note" role="alert">
      <p>{m.mail_page_failed()}</p>
      <Button onclick={() => void store.loadAccounts()}>{m.mail_retry()}</Button>
    </div>
  {:else if store.accounts.length === 0}
    <p class="note">{m.mail_rules_need_account()}</p>
  {:else}
    <RuleEditor {store} />
  {/if}
</div>

<style>
  .mail-rules {
    min-block-size: 120px;
    color: var(--color-text);
  }

  .note {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-body);
  }
</style>
