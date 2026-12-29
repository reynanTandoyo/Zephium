<!--
  Accounts: add a CalDAV account (address, then sign-in), subscribe to an ICS
  address, remove an account. A Google or Microsoft account is added with the
  shared account form (the same one Mail and Settings use), which can add the
  mailbox from the same sign-in. A password lives in the CalDAV form only while
  it is typed: it is cleared the moment it is submitted, and never shown or kept.
  A CalDAV account's password can be replaced in place (T-779); the calendar
  list's "Sign in again" opens this panel with that field focused.
-->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import { Cancel01Icon } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import Button from "$shared/ui/Button";
  import Field from "$shared/ui/Field";
  import IconButton from "$shared/ui/IconButton";
  import { calendar, calendarPasswordRequest } from "$domain/calendar";
  import type { CalendarFault } from "$domain/calendar";
  import { AccountRow, AddAccountForm, AddAccountRow } from "$features/accounts";
  import { faultText } from "../lib/format";

  // A webcal link from outside passes its address here (T-1542).
  let {
    onclose,
    embedded = false,
    feed,
  }: { onclose?: () => void; embedded?: boolean; feed?: string } = $props();

  type Step = "list" | "choose" | "address" | "sign-in" | "subscribe" | "provider";
  let step = $state<Step>("list");
  let address = $state("");
  let serverUrl = $state("");
  let username = $state("");
  let password = $state("");
  let name = $state("");
  let feedUrl = $state("");
  let fault = $state<CalendarFault | null>(null);
  let finding = $state(false);
  let removing = $state<string | null>(null);

  const adding = $derived(calendar.busy() === "account");

  function go(next: Step) {
    step = next;
    fault = null;
    password = "";
  }

  async function find(event: SubmitEvent) {
    event.preventDefault();
    if (finding || address.trim() === "") return;
    finding = true;
    fault = null;
    const result = await calendar.discover(address);
    finding = false;
    if (!result.ok) {
      fault = result.error;
      return;
    }
    serverUrl = result.value.server_url;
    username = result.value.username;
    step = "sign-in";
  }

  async function signIn(event: SubmitEvent) {
    event.preventDefault();
    if (adding) return;
    // The secret leaves the form before the call, win or lose.
    const secret = password;
    password = "";
    fault = null;
    const result = await calendar.addAccount(serverUrl, username, secret, name.trim() || null);
    if (!result.ok) {
      fault = result.error;
      return;
    }
    address = serverUrl = username = name = "";
    go("list");
  }

  const kindLabel = (kind: string) =>
    kind === "caldav"
      ? m.calendar_account_caldav()
      : kind === "google"
        ? m.calendar_account_google()
        : kind === "microsoft"
          ? m.calendar_account_microsoft()
          : m.calendar_account_subscription();

  // One account row is open at a time; its actions live inside it (T-1527).
  let openId = $state<string | null>(null);
  const bodyId = (id: string) => `calendar-account-${id}`;

  function toggle(id: string) {
    // Closing or switching rows drops a typed password and a pending removal.
    closePassword();
    removing = null;
    openId = openId === id ? null : id;
  }

  async function subscribe(event: SubmitEvent) {
    event.preventDefault();
    if (adding) return;
    fault = null;
    const result = await calendar.addSubscription(feedUrl, name);
    if (!result.ok) {
      fault = result.error;
      return;
    }
    feedUrl = name = "";
    go("list");
  }

  // Replacing a CalDAV password (T-779): one account's field at a time. The
  // password leaves the field before the call, win or lose; "saved" shows
  // only after native code says the server accepted it.
  let changing = $state<string | null>(null);
  let newPassword = $state("");
  let savingPassword = $state(false);
  let saved = $state<string | null>(null);
  let passwordFault = $state<CalendarFault | null>(null);
  const passwordFormId = (id: string) => `calendar-password-${id}`;

  function openPassword(id: string) {
    step = "list";
    openId = id;
    removing = null;
    changing = id;
    newPassword = "";
    saved = null;
    passwordFault = null;
    void tick().then(() => {
      const form = document.getElementById(passwordFormId(id));
      form?.scrollIntoView({ block: "nearest" });
      form?.querySelector<HTMLInputElement>("input")?.focus();
    });
  }

  function closePassword() {
    changing = null;
    newPassword = "";
    passwordFault = null;
  }

  // The calendar list's "Sign in again" asked for this account's field.
  $effect(() => {
    const id = calendarPasswordRequest.current();
    if (id === null) return;
    const known = calendar.accounts().some((account) => account.id === id);
    if (known && calendarPasswordRequest.take(id)) untrack(() => openPassword(id));
  });

  // An outside webcal link opens the subscribe step with its address filled in;
  // nothing is subscribed until the person submits the form (T-1542).
  $effect(() => {
    const value = feed;
    if (value)
      untrack(() => {
        feedUrl = value;
        go("subscribe");
      });
  });

  async function savePassword(event: SubmitEvent, id: string) {
    event.preventDefault();
    const secret = newPassword;
    newPassword = "";
    if (savingPassword || secret === "") return;
    savingPassword = true;
    passwordFault = null;
    const result = await calendar.updateCaldavPassword(id, secret);
    savingPassword = false;
    if (!result.ok) {
      passwordFault = result.error;
      return;
    }
    changing = null;
    saved = id;
  }

  async function remove(id: string) {
    fault = null;
    const result = await calendar.removeAccount(id);
    removing = null;
    if (!result.ok) fault = result.error;
  }
</script>

<section class="accounts" class:embedded aria-label={m.calendar_accounts_title()}>
  {#if !embedded}
    <header>
      <h2>{m.calendar_accounts_title()}</h2>
      <IconButton
        icon={Cancel01Icon}
        label={m.calendar_close()}
        size={14}
        buttonSize={28}
        onclick={onclose}
      />
    </header>
  {/if}

  {#if step === "list"}
    {#if calendar.accounts().length === 0}
      <p class="note">{m.calendar_no_accounts()}</p>
    {/if}
    <ul class="list">
      {#each calendar.accounts() as account (account.id)}
        <li>
          <AccountRow
            kind={account.kind === "subscription" ? "feed" : account.kind}
            title={account.name}
            meta={kindLabel(account.kind) + (account.username ? ` · ${account.username}` : "")}
            expanded={openId === account.id}
            controls={bodyId(account.id)}
            onselect={() => toggle(account.id)}
          />
          <div class="body" id={bodyId(account.id)} hidden={openId !== account.id}>
            {#if removing === account.id}
              <p class="note" role="alert">{m.calendar_remove_confirm({ name: account.name })}</p>
              <div class="actions">
                <Button variant="danger" pending={adding} onclick={() => void remove(account.id)}>
                  {m.calendar_remove()}
                </Button>
                <Button disabled={adding} onclick={() => (removing = null)}
                  >{m.calendar_cancel()}</Button
                >
              </div>
            {:else}
              {#if account.kind === "caldav" && changing !== account.id}
                <Button
                  variant="ghost"
                  size="compact"
                  aria-label={m.calendar_password_change_for({ name: account.name })}
                  onclick={() => openPassword(account.id)}>{m.calendar_password_change()}</Button
                >
              {/if}
              <Button variant="ghost" size="compact" onclick={() => (removing = account.id)}>
                {m.calendar_remove()}
              </Button>
            {/if}
            {#if changing === account.id}
              <form
                class="password"
                id={passwordFormId(account.id)}
                aria-label={m.calendar_password_change_for({ name: account.name })}
                onsubmit={(event) => void savePassword(event, account.id)}
              >
                <Field
                  label={m.calendar_password_new()}
                  type="password"
                  autocomplete="current-password"
                  disabled={savingPassword}
                  bind:value={newPassword}
                  onkeydown={(event) => {
                    if (event.key === "Escape") closePassword();
                  }}
                />
                {#if passwordFault}
                  <p class="error" role="alert">{faultText(passwordFault)}</p>
                {/if}
                <div class="actions">
                  <Button
                    type="submit"
                    variant="primary"
                    pending={savingPassword}
                    disabled={newPassword === ""}>{m.calendar_password_save()}</Button
                  >
                  <Button disabled={savingPassword} onclick={closePassword}
                    >{m.calendar_cancel()}</Button
                  >
                </div>
              </form>
            {:else if saved === account.id}
              <p class="note saved" role="status">{m.calendar_password_saved()}</p>
            {/if}
          </div>
        </li>
      {/each}
      <li>
        <AddAccountRow label={m.accounts_add()} onclick={() => go("choose")} />
      </li>
    </ul>
    {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
  {:else if step === "choose"}
    <div class="choices">
      <Button variant="primary" onclick={() => go("address")}>{m.calendar_add_caldav()}</Button>
      <Button onclick={() => go("subscribe")}>{m.calendar_add_subscription()}</Button>
      <Button onclick={() => go("provider")}>{m.accounts_add_provider()}</Button>
      <Button variant="ghost" onclick={() => go("list")}>{m.calendar_cancel()}</Button>
    </div>
  {:else if step === "address"}
    <form onsubmit={find} aria-label={m.calendar_add_caldav()}>
      <Field
        label={m.calendar_field_address()}
        hint={m.calendar_field_address_hint()}
        bind:value={address}
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        required
      />
      {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
      <div class="actions">
        <Button type="submit" variant="primary" pending={finding}>{m.calendar_continue()}</Button>
        <Button disabled={finding} onclick={() => go("list")}>{m.calendar_cancel()}</Button>
      </div>
    </form>
  {:else if step === "sign-in"}
    <form onsubmit={signIn} aria-label={m.calendar_add_caldav()}>
      <Field label={m.calendar_field_server()} bind:value={serverUrl} autocomplete="off" required />
      <Field
        label={m.calendar_field_username()}
        bind:value={username}
        autocomplete="username"
        required
      />
      <Field
        label={m.calendar_field_password()}
        type="password"
        bind:value={password}
        autocomplete="current-password"
        required
      />
      <Field label={m.calendar_field_name()} bind:value={name} autocomplete="off" />
      {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
      <div class="actions">
        <Button type="submit" variant="primary" pending={adding}>{m.calendar_sign_in()}</Button>
        <Button disabled={adding} onclick={() => go("address")}>{m.calendar_back()}</Button>
      </div>
    </form>
  {:else if step === "provider"}
    <AddAccountForm
      embedded
      colourSeed={calendar.accounts().length}
      options={{ focus: "calendar" }}
      onadded={() => {
        go("list");
        void calendar.refresh();
        if (!embedded) onclose?.();
      }}
      oncancel={() => go("list")}
    />
  {:else}
    <form onsubmit={subscribe} aria-label={m.calendar_add_subscription()}>
      <Field
        label={m.calendar_field_feed()}
        hint={m.calendar_field_feed_hint()}
        bind:value={feedUrl}
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        required
      />
      <Field label={m.calendar_field_name()} bind:value={name} autocomplete="off" required />
      {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
      <div class="actions">
        <Button type="submit" variant="primary" pending={adding}>{m.calendar_subscribe()}</Button>
        <Button disabled={adding} onclick={() => go("list")}>{m.calendar_cancel()}</Button>
      </div>
    </form>
  {/if}
</section>

<style>
  .accounts {
    display: grid;
    align-content: start;
    gap: 12px;
    padding: 16px;
    color: var(--color-text);
  }

  /* In Settings the page's own group frames it. */
  .accounts.embedded {
    padding: 0;
  }

  header {
    display: flex;
    align-items: center;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--text-title);
    font-weight: 600;
  }

  form {
    display: grid;
    gap: 12px;
  }

  .list {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .list > li + li {
    border-block-start: 1px solid var(--color-border);
  }

  .body:not([hidden]) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 0 12px 12px;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  /* The password field and its answer take the row's full width. */
  .password,
  .saved,
  .body > .note {
    flex-basis: 100%;
  }

  .choices {
    display: grid;
    gap: 8px;
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
