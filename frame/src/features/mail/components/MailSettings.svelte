<!--
  Mail settings: one collapsible section per account (T-791, DEC-086) with its
  display name, colour, signature, other addresses and sign-in, their order
  (small up and down arrows on each header, T-841), removing one
  after a confirmation, the account new messages start from, and clearing
  stored mail on this device. Rules, contacts and encryption have their own
  Settings pages (T-916). The server is not edited here; removing and adding
  the account again changes it.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import type { MailFailure, MailStore } from "$domain/mail";
  import { preferences } from "$domain/preferences";
  import { ListMotion } from "$shared/lib/list-motion";
  import Button from "$shared/ui/Button";
  import Select from "$shared/ui/Select";
  import SettingsGroup from "$shared/ui/SettingsGroup";
  import { AddAccountRow } from "$features/accounts";
  import { reasonText } from "../lib/text";
  import AccountEditor from "./AccountEditor.svelte";

  let {
    store,
    onadd,
    onback,
    embedded = false,
  }: { store: MailStore; onadd: () => void; onback?: () => void; embedded?: boolean } = $props();

  // A saved id that no account has any more shows (and acts) as the first account.
  const defaultId = $derived(
    store.accounts.some((a) => a.id === preferences.value("mail.default_account"))
      ? preferences.value("mail.default_account")
      : "",
  );
  const defaultOptions = $derived([
    { value: "", label: m.mail_default_account_first() },
    ...store.accounts.map((a) => ({ value: a.id, label: a.display_name || a.email })),
  ]);

  // Moving an account slides the rows to their new places (reduced motion: at
  // once); the order itself is saved by the store, once per move.
  let list = $state<HTMLElement | undefined>();
  const motion = new ListMotion();
  const order = $derived(store.accounts.map((a) => a.id).join(" "));
  $effect.pre(() => {
    void order;
    untrack(() => motion.capture(list));
  });
  $effect(() => {
    void order;
    untrack(() => motion.play(list));
  });

  let confirmingClear = $state(false);
  let clearing = $state(false);
  let clearState = $state<"idle" | "done" | MailFailure>("idle");

  async function clearCache() {
    clearing = true;
    const outcome = await store.clearCache();
    clearing = false;
    confirmingClear = false;
    clearState = outcome.ok ? "done" : outcome.error;
  }
</script>

<section
  class="settings"
  class:embedded
  aria-labelledby={embedded ? undefined : "mail-settings-title"}
>
  {#if !embedded}
    <header>
      <h2 id="mail-settings-title">{m.mail_settings_title()}</h2>
      {#if onback}
        <Button variant="ghost" onclick={onback}>{m.mail_settings_back()}</Button>
      {/if}
    </header>
  {/if}

  <SettingsGroup title={m.mail_settings_title()}>
    <div class="card-body">
      {#if store.notice?.action === "account" || store.notice?.action === "order"}
        <p class="bad" role="alert">
          {m.mail_notice_failed({ reason: reasonText(store.notice.error) })}
        </p>
      {/if}

      <ul class="accounts" bind:this={list}>
        {#each store.accounts as account, index (account.id)}
          <AccountEditor {store} {account} {index} count={store.accounts.length} />
        {/each}
      </ul>

      <div class="add" class:ordered={store.accounts.length > 1}>
        <AddAccountRow label={m.accounts_add()} onclick={onadd} />
      </div>
    </div>
  </SettingsGroup>

  {#if store.accounts.length > 1}
    <SettingsGroup title={m.mail_default_account_title()}>
      <div class="card-body stack">
        <p class="explain">{m.mail_default_account_help()}</p>
        <Select
          label={m.mail_default_account_title()}
          labelHidden
          value={defaultId}
          disabled={preferences.saving()}
          options={defaultOptions}
          onchange={(value) => void preferences.set("mail.default_account", value)}
        />
      </div>
    </SettingsGroup>
  {/if}

  <SettingsGroup title={m.mail_settings_cache_title()}>
    <div class="card-body stack">
      <p class="explain">{m.mail_settings_cache_explain()}</p>
      <div class="bar">
        <Button
          disabled={confirmingClear || clearing}
          onclick={() => {
            clearState = "idle";
            confirmingClear = true;
          }}
        >
          {m.mail_settings_cache_clear()}
        </Button>
        {#if clearState === "done"}
          <span class="muted" role="status">{m.mail_settings_cache_cleared()}</span>
        {/if}
      </div>
      {#if clearState !== "idle" && clearState !== "done"}
        <p class="bad" role="alert">
          {m.mail_notice_failed({ reason: reasonText(clearState) })}
        </p>
      {/if}
      {#if confirmingClear}
        <div class="confirm" role="alertdialog" aria-label={m.mail_settings_cache_clear()}>
          <p>{m.mail_settings_cache_confirm()}</p>
          <div class="bar">
            <Button variant="danger" pending={clearing} onclick={() => void clearCache()}>
              {m.mail_settings_cache_clear()}
            </Button>
            <Button disabled={clearing} onclick={() => (confirmingClear = false)}>
              {m.mail_settings_cancel()}
            </Button>
          </div>
        </div>
      {/if}
    </div>
  </SettingsGroup>
</section>

<style>
  .settings {
    display: grid;
    align-content: start;
    inline-size: min(100%, 640px);
    margin-inline: auto;
    padding: 24px 16px;
    color: var(--color-text);
  }

  /* In Settings the page owns the width and padding, and its own heading. */
  .settings.embedded {
    inline-size: auto;
    margin-inline: 0;
    padding: 0;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-block-end: 16px;
  }

  h2 {
    margin: 0;
    font-size: var(--text-title);
    font-weight: 600;
  }

  .card-body {
    padding: 14px 16px;
  }

  .stack {
    display: grid;
    gap: 10px;
  }

  .accounts {
    display: grid;
    gap: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .accounts > :global(li + li),
  .add {
    border-block-start: 1px solid var(--color-border);
  }

  /* Account rows with reorder arrows start their text one arrow column
     (24px, plus the 8px gap) further in; the Add row follows (T-1555). */
  .add.ordered {
    padding-inline-start: 32px;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .bad {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-body);
  }

  .explain,
  .confirm p {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--text-label);
  }

  .muted {
    color: var(--color-text-muted);
    font-size: var(--text-label);
  }

  .confirm {
    display: grid;
    gap: 10px;
    padding-top: 8px;
    border-top: 1px solid var(--color-border);
  }
</style>
