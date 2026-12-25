<!--
  Settings > Accounts (T-234, T-247): Android-style account list — one plain
  row per account (provider mark, address, provider/type line) with an "Add
  account" row with a plus at the end, even when the list is empty. Clicking an
  account opens its detail view (per-account Mail/Calendar switches and Remove)
  inside the same container; clicking "Add account" opens the shared form with
  Cancel/Back returning to the list. An account with a sign-in has the shared
  Sign in again block beside Remove (T-790, DEC-085): locked while native code
  reports the sign-in valid, usable when its mail or calendar sign-in failed.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    Add01Icon,
    Alert02Icon,
    ArrowLeft02Icon,
    ArrowRight01Icon,
    Calendar01Icon,
    Mail01Icon,
  } from "@hugeicons/core-free-icons";
  import * as m from "$shared/i18n/messages";
  import { AccountDirectory, canAddCalendar, canAddMail } from "$domain/accounts";
  import type { AccountEntry, EntryKind } from "$domain/accounts";
  import type { AddedAccounts, SetupOptions } from "$domain/account-setup";
  import { preferences } from "$domain/preferences";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import Switch from "$shared/ui/Switch";
  import { tooltip } from "$shared/ui/Tooltip";
  import { faultText } from "../lib/text";
  import AddAccountForm from "./AddAccountForm.svelte";
  import SignInAgain from "./SignInAgain.svelte";

  let {
    onpassword,
  }: {
    /**
     * Sign in again on a password account (a mailbox or a CalDAV calendar)
     * whose sign-in failed: open the place where its password is typed.
     */
    onpassword?: (entry: AccountEntry) => void;
  } = $props();

  const directory = new AccountDirectory();
  onMount(() => {
    void directory.start();
    return () => directory.dispose();
  });

  const mailOn = $derived(preferences.enabled("mail"));
  const calendarOn = $derived(preferences.enabled("calendar"));

  type Confirm = { key: string; half: "mail" | "calendar" | "all" };
  let confirming = $state<Confirm | null>(null);
  let selectedKey = $state<string | null>(null);
  let adding = $state<SetupOptions | null>(null);
  let notice = $state<string | null>(null);
  /** A switch holds its own position; a refused or cancelled change re-reads the truth. */
  let revision = $state(0);

  const selectedEntry = $derived(
    selectedKey === null
      ? null
      : (directory.entries.find((entry) => entry.key === selectedKey) ?? null),
  );

  const kindLabel = (kind: EntryKind) =>
    kind === "google"
      ? m.accounts_kind_google()
      : kind === "microsoft"
        ? m.accounts_kind_microsoft()
        : kind === "imap"
          ? m.accounts_kind_imap()
          : kind === "caldav"
            ? m.accounts_kind_caldav()
            : m.accounts_kind_feed();

  const rowTitle = (entry: AccountEntry) => entry.address || entry.name;

  /** A subscription has no sign-in; every other account does. */
  const hasSignIn = (entry: AccountEntry) => entry.kind !== "feed";

  function openDetail(entry: AccountEntry) {
    notice = null;
    confirming = null;
    selectedKey = entry.key;
  }

  let root = $state<HTMLElement | undefined>();

  /** The warning mark on a row: open the account and land on "Sign in again". */
  async function openSignIn(entry: AccountEntry) {
    openDetail(entry);
    await tick();
    root?.querySelector<HTMLElement>(".detail-actions .actions > button")?.focus();
  }

  function backToList() {
    confirming = null;
    selectedKey = null;
  }

  function toggleMail(entry: AccountEntry, on: boolean) {
    notice = null;
    if (!on) {
      confirming = { key: entry.key, half: entry.calendar ? "mail" : "all" };
      return;
    }
    if (!canAddMail(entry) || !entry.provider) return;
    // Mail for an account that only has its calendar: sign in again, mail only.
    adding = {
      focus: "any",
      provider: entry.provider,
      email: entry.address,
      mail: true,
      calendar: false,
      lock: true,
    };
  }

  function toggleCalendar(entry: AccountEntry, on: boolean) {
    notice = null;
    if (!on) {
      confirming = { key: entry.key, half: entry.mail ? "calendar" : "all" };
      return;
    }
    if (!canAddCalendar(entry) || !entry.provider) return;
    adding = {
      focus: "any",
      provider: entry.provider,
      email: entry.address,
      mail: false,
      calendar: true,
      lock: true,
    };
  }

  async function confirmed(entry: AccountEntry, choice: Confirm) {
    // Removing both halves starts with the mailbox: its cache is the larger one.
    const mailDone =
      choice.half === "calendar" || !entry.mail ? true : await directory.removeMail(entry);
    if (mailDone && choice.half !== "mail" && entry.calendar) await directory.removeCalendar(entry);
    confirming = null;
    revision += 1;
    if (mailDone && choice.half === "all") selectedKey = null;
  }

  const confirmText = (entry: AccountEntry, half: Confirm["half"]) =>
    half === "mail"
      ? m.accounts_confirm_mail({ name: entry.name })
      : half === "calendar"
        ? m.accounts_confirm_calendar({ name: entry.name })
        : m.accounts_confirm_all({ name: entry.name });

  function added(result: AddedAccounts) {
    adding = null;
    selectedKey = null;
    notice = result.calendarFailure ? null : m.accounts_added();
    void directory.load();
  }

  const fault = $derived(directory.changeFault ?? directory.mailFault ?? directory.calendarFault);
</script>

{#snippet providerMark(kind: EntryKind)}
  <span class="mark" data-kind={kind} aria-hidden="true">
    {#if kind === "google"}
      <svg viewBox="0 0 24 24" width="20" height="20" focusable="false">
        <path
          fill="#4285F4"
          d="M21.8 12.23c0-.68-.06-1.36-.18-2.02H12v3.83h5.5a4.7 4.7 0 0 1-2.04 3.08v2.56h3.3c1.93-1.78 3.04-4.4 3.04-7.45Z"
        />
        <path
          fill="#34A853"
          d="M12 22c2.76 0 5.08-.91 6.77-2.47l-3.3-2.56c-.92.62-2.09.98-3.47.98-2.67 0-4.93-1.8-5.74-4.22H2.85v2.64A10.22 10.22 0 0 0 12 22Z"
        />
        <path
          fill="#FBBC05"
          d="M6.26 13.73a6.14 6.14 0 0 1 0-3.46V7.63H2.85a10.22 10.22 0 0 0 0 8.74l3.41-2.64Z"
        />
        <path
          fill="#EA4335"
          d="M12 6.05c1.5 0 2.85.52 3.91 1.53l2.93-2.93C17.07 2.99 14.76 2 12 2a10.22 10.22 0 0 0-9.15 5.63l3.41 2.64C7.07 7.85 9.33 6.05 12 6.05Z"
        />
      </svg>
    {:else if kind === "microsoft"}
      <svg viewBox="0 0 24 24" width="18" height="18" focusable="false">
        <rect x="2" y="2" width="9.2" height="9.2" fill="#F25022" />
        <rect x="12.8" y="2" width="9.2" height="9.2" fill="#7FBA00" />
        <rect x="2" y="12.8" width="9.2" height="9.2" fill="#00A4EF" />
        <rect x="12.8" y="12.8" width="9.2" height="9.2" fill="#FFB900" />
      </svg>
    {:else if kind === "imap"}
      <Icon icon={Mail01Icon} size={18} />
    {:else}
      <Icon icon={Calendar01Icon} size={18} />
    {/if}
  </span>
{/snippet}

<div class="accounts" bind:this={root}>
  {#if adding}
    <AddAccountForm
      embedded
      colourSeed={directory.entries.length}
      options={{
        ...adding,
        known: () => directory.entries.flatMap((entry) => (entry.mail ? [entry.mail.email] : [])),
      }}
      onadded={added}
      oncancel={() => (adding = null)}
    />
  {:else if directory.state === "idle" || directory.state === "loading"}
    <p class="note" role="status">{m.accounts_loading()}</p>
  {:else if directory.state === "failed"}
    <div class="note" role="alert">
      <p>{m.accounts_read_failed()}</p>
      <Button onclick={() => void directory.load()}>{m.mail_retry()}</Button>
    </div>
  {:else if selectedEntry}
    <div class="detail" data-kind={selectedEntry.kind}>
      <div class="detail-bar">
        <Button variant="ghost" size="compact" onclick={backToList}>
          <Icon icon={ArrowLeft02Icon} size={15} />
          {m.ui_back()}
        </Button>
      </div>
      <div class="detail-head">
        {@render providerMark(selectedEntry.kind)}
        <div class="who">
          <strong>{rowTitle(selectedEntry)}</strong>
          <span class="meta">
            {selectedEntry.address && selectedEntry.name !== selectedEntry.address
              ? `${selectedEntry.name} · ${kindLabel(selectedEntry.kind)}`
              : kindLabel(selectedEntry.kind)}
          </span>
        </div>
      </div>
      <div class="detail-body">
        {#key revision}
          {#if mailOn}
            <div class="detail-row">
              <Switch
                label={m.accounts_mail()}
                checked={selectedEntry.mail !== null}
                disabled={directory.changing ||
                  (selectedEntry.mail === null && !canAddMail(selectedEntry))}
                onchange={(on) => toggleMail(selectedEntry, on)}
              />
            </div>
          {/if}
          {#if calendarOn}
            <div class="detail-row">
              <Switch
                label={m.accounts_calendar()}
                checked={selectedEntry.calendar !== null}
                disabled={directory.changing ||
                  (selectedEntry.calendar === null && !canAddCalendar(selectedEntry))}
                onchange={(on) => toggleCalendar(selectedEntry, on)}
              />
            </div>
          {/if}
        {/key}
        {#snippet remove()}
          <Button
            variant="danger"
            size="compact"
            disabled={directory.changing}
            onclick={() => (confirming = { key: selectedEntry.key, half: "all" })}
          >
            {m.accounts_remove()}
          </Button>
        {/snippet}
        {#if hasSignIn(selectedEntry)}
          <!-- The sign-in's state, Sign in again (and Cancel while the browser
               waits) in one row with Remove at its end; the state comes from
               native code, so the button unlocks only when it failed. -->
          <div class="detail-actions">
            <SignInAgain
              mail={selectedEntry.mail}
              calendar={selectedEntry.calendar}
              name={rowTitle(selectedEntry)}
              failed={directory.signInFailed(selectedEntry)}
              message={m.accounts_sign_in_failed()}
              partner={false}
              onpassword={onpassword ? () => onpassword(selectedEntry) : undefined}
              onsignedin={() => void directory.load()}
              trailing={remove}
            />
          </div>
        {:else}
          <div class="detail-actions">{@render remove()}</div>
        {/if}
        {#if confirming?.key === selectedEntry.key}
          {@const choice = confirming}
          <div class="confirm" role="alertdialog" aria-label={m.accounts_remove()}>
            <p>{confirmText(selectedEntry, choice.half)}</p>
            <div class="actions">
              <Button
                variant="danger"
                size="compact"
                pending={directory.changing}
                onclick={() => void confirmed(selectedEntry, choice)}
              >
                {m.accounts_remove()}
              </Button>
              <Button
                size="compact"
                disabled={directory.changing}
                onclick={() => {
                  confirming = null;
                  revision += 1;
                }}
              >
                {m.mail_settings_cancel()}
              </Button>
            </div>
          </div>
        {/if}
      </div>
      <p class="status" role="status" aria-live="polite">
        {#if fault}{m.accounts_problem({ reason: faultText(fault) })}{:else if notice}{notice}{/if}
      </p>
    </div>
  {:else}
    <ul class="list">
      {#each directory.entries as entry (entry.key)}
        {@const signInFailed = hasSignIn(entry) && directory.signInFailed(entry)}
        <li class="entry" data-kind={entry.kind}>
          <button
            type="button"
            class="row-button"
            class:marked={signInFailed}
            disabled={directory.changing}
            onclick={() => openDetail(entry)}
          >
            {@render providerMark(entry.kind)}
            <span class="who">
              <strong>{rowTitle(entry)}</strong>
              <span class="meta">{kindLabel(entry.kind)}</span>
            </span>
            <span class="chevron" aria-hidden="true">
              <Icon icon={ArrowRight01Icon} size={16} />
            </span>
          </button>
          {#if signInFailed}
            <button
              type="button"
              class="sign-in-mark"
              aria-label={`${rowTitle(entry)}: ${m.accounts_sign_in_failed()}`}
              use:tooltip={{ label: m.accounts_sign_in_failed() }}
              disabled={directory.changing}
              onclick={() => void openSignIn(entry)}
            >
              <Icon icon={Alert02Icon} size={16} />
            </button>
          {/if}
        </li>
      {/each}
      <li class="entry add-entry">
        <button
          type="button"
          class="row-button add-row"
          disabled={directory.changing}
          onclick={() => (adding = { focus: "any" })}
        >
          <span class="mark add-mark" aria-hidden="true">
            <Icon icon={Add01Icon} size={18} />
          </span>
          <span class="who">
            <strong>{m.accounts_add()}</strong>
          </span>
        </button>
      </li>
    </ul>
    <!-- Always there, so a message arriving never moves what follows. -->
    <p class="status" role="status" aria-live="polite">
      {#if fault}{m.accounts_problem({ reason: faultText(fault) })}{:else if notice}{notice}{/if}
    </p>
    <p class="note">{m.accounts_list_note()}</p>
  {/if}
</div>

<style>
  .accounts {
    display: grid;
    align-content: start;
    gap: 12px;
    min-block-size: 120px;
    color: var(--color-text);
  }

  .list {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entry {
    position: relative;
    min-inline-size: 0;
  }

  .row-button {
    display: flex;
    align-items: center;
    gap: 12px;
    inline-size: 100%;
    box-sizing: border-box;
    min-block-size: 56px;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-text);
    text-align: start;
    cursor: pointer;
    transition: background-color var(--motion-fast) var(--ease-out);
  }

  .row-button:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .row-button:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .row-button:hover:not(:disabled) {
    background: var(--color-fill);
  }

  /* Room for the warning mark, which lies beside the chevron. */
  .row-button.marked {
    padding-inline-end: 72px;
  }

  .row-button.marked .chevron {
    position: absolute;
    inset-inline-end: 12px;
  }

  .sign-in-mark {
    position: absolute;
    inset-block: 0;
    inset-inline-end: 36px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: 28px;
    block-size: 28px;
    margin-block: auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-danger);
    cursor: pointer;
  }

  .sign-in-mark:hover:not(:disabled) {
    background: var(--color-fill);
  }

  .sign-in-mark:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: 32px;
    block-size: 32px;
    border-radius: 999px;
    background: var(--color-fill);
    color: var(--color-text);
  }

  .add-mark {
    background: transparent;
    color: var(--color-muted);
  }

  .who {
    display: grid;
    flex: 1 1 0;
    min-inline-size: 0;
  }

  strong {
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chevron {
    display: inline-flex;
    flex: none;
    color: var(--color-muted);
  }

  .detail {
    display: grid;
    gap: 12px;
  }

  .detail-bar {
    display: flex;
    align-items: center;
  }

  .detail-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 4px 4px 8px;
    border-bottom: 1px solid var(--color-border);
  }

  .detail-body {
    position: relative;
    display: grid;
    gap: 12px;
    padding: 4px 0;
  }

  .detail-row {
    display: flex;
    align-items: center;
    min-block-size: 40px;
  }

  .detail-actions {
    display: grid;
    justify-items: start;
    padding-top: 12px;
    border-top: 1px solid var(--color-border);
  }

  .detail-actions > :global(.sign-in-again) {
    justify-self: stretch;
  }

  /* Covers the detail controls: nothing above or below moves when confirming. */
  .confirm {
    position: absolute;
    inset: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    box-sizing: border-box;
    padding: 10px 12px;
    overflow: auto;
    border-radius: var(--radius-row);
    background: var(--color-surface);
    box-shadow: var(--shadow-card);
  }

  .confirm p {
    flex: 1 1 200px;
    margin: 0;
    font-size: var(--text-label);
    line-height: 1.4;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .status {
    margin: 0;
    min-block-size: 1.5em;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }

  @media (prefers-reduced-motion: reduce) {
    .row-button {
      transition: none;
    }
  }
</style>
