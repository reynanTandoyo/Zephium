<!--
  Settings > AI > Ask Zephium, under the main email switch (T-1294): one switch
  per mail account that may send without asking. The list is always there and
  never moves. While the main switch is off (`disabled`) its switches show what
  is stored and cannot be changed. What is on is stored in
  assist.auto_send_accounts, one id per line.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { commands, type MailAccountV1 } from "$shared/ipc/bindings";
  import { preferences } from "$domain/preferences";
  import SettingsRow from "$shared/ui/SettingsRow";
  import Switch from "$shared/ui/Switch";

  let { disabled = false }: { disabled?: boolean } = $props();

  let accounts = $state.raw<MailAccountV1[]>([]);
  /** False until the read answers. A failed read keeps the reserved row blank. */
  let loaded = $state(false);

  const listed = $derived(
    preferences.value("assist.auto_send_accounts").split("\n").filter(Boolean),
  );

  async function load() {
    try {
      const reply = await commands.mailAccounts();
      if (reply.status === "ok") {
        accounts = reply.data;
        loaded = true;
      }
    } catch {
      /* The reserved row stays blank. */
    }
  }

  onMount(() => {
    void load();
  });

  /** Turning an account on appends its id; turning it off removes it. Other ids are kept. */
  function toggle(id: string, next: boolean) {
    const kept = listed.filter((item) => item !== id);
    void preferences.set("assist.auto_send_accounts", (next ? [...kept, id] : kept).join("\n"));
  }
</script>

<div class="head">
  <h3>{m.assist_auto_send_accounts()}</h3>
  <p>{m.assist_auto_send_accounts_help()}</p>
</div>
{#if loaded && accounts.length > 0}
  {#each accounts as account (account.id)}
    <SettingsRow title={account.display_name} description={account.email}>
      <Switch
        label={account.display_name}
        labelHidden
        checked={listed.includes(account.id)}
        disabled={disabled || preferences.saving()}
        onchange={(next) => toggle(account.id, next)}
      />
    </SettingsRow>
  {/each}
{:else}
  <!-- One row of the same height as an account row, reserved while loading and shown with "none". -->
  <SettingsRow
    title={loaded ? m.assist_auto_send_none() : "\u00a0"}
    description={"\u00a0"}
  >
    <span class="reserve" aria-hidden="true"></span>
  </SettingsRow>
{/if}

<style>
  .head {
    box-sizing: border-box;
    padding: 14px 18px 0;
    min-inline-size: 0;
  }

  h3 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--text-page-title);
    font-weight: 500;
    line-height: 19px;
    letter-spacing: -0.008em;
    overflow-wrap: anywhere;
  }

  p {
    margin: 2px 0 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 18px;
    overflow-wrap: anywhere;
    text-wrap: pretty;
  }
</style>
