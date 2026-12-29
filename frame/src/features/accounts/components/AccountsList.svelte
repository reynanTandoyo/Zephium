<!--
  Settings > Accounts (T-234, T-247): Android-style account list — one shared
  account row per account (T-1523, T-1524: provider mark, address, provider/type
  line) with a thin line between the rows and an "Add account" row with a plus at
  the end, even when the list is empty. Clicking an
  account opens its detail view (per-account Mail/Calendar switches and Remove)
  inside the same container; clicking "Add account" opens the shared form with
  Cancel/Back returning to the list. An account with a sign-in has the shared
  Sign in again block beside Remove (T-790, DEC-085): locked while native code
  reports the sign-in valid, usable when its mail or calendar sign-in failed.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { Alert02Icon, ArrowLeft02Icon } from "@hugeicons/core-free-icons";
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
  import AccountMark from "./AccountMark.svelte";
  import AccountRow from "./AccountRow.svelte";
  import AddAccountForm from "./AddAccountForm.svelte";
  import AddAccountRow from "./AddAccountRow.svelte";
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

  const rowTitle = (entry: AccountEntry) => entry.name || entry.address;

  /** What a control's label calls the account: the address tells two alike names apart. */
  const rowAddress = (entry: AccountEntry) => entry.address || entry.name;

  /** The line under the title, in the list row and in the detail head alike. */
  const rowMeta = (entry: AccountEntry) =>
    entry.address && entry.address !== rowTitle(entry)
      ? `${entry.address} · ${kindLabel(entry.kind)}`
      : kindLabel(entry.kind);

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
        <AccountMark kind={selectedEntry.kind} />
        <div class="who">
          <strong>{rowTitle(selectedEntry)}</strong>
          <span class="meta">{rowMeta(selectedEntry)}</span>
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
              name={rowAddress(selectedEntry)}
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
        {#snippet signInMark()}
          <button
            type="button"
            class="sign-in-mark"
            aria-label={`${rowAddress(entry)}: ${m.accounts_sign_in_failed()}`}
            use:tooltip={{ label: m.accounts_sign_in_failed() }}
            disabled={directory.changing}
            onclick={() => void openSignIn(entry)}
          >
            <Icon icon={Alert02Icon} size={16} />
          </button>
        {/snippet}
        <li class="entry" data-kind={entry.kind}>
          <AccountRow
            kind={entry.kind}
            title={rowTitle(entry)}
            meta={rowMeta(entry)}
            disabled={directory.changing}
            onselect={() => openDetail(entry)}
            aside={signInFailed ? signInMark : undefined}
          />
        </li>
      {/each}
      <li class="entry add-entry">
        <AddAccountRow
          label={m.accounts_add()}
          disabled={directory.changing}
          onclick={() => (adding = { focus: "any" })}
        />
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
    gap: 0;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entry {
    min-inline-size: 0;
  }

  /* A thin line between the rows, not a gap. */
  .list > li + li {
    border-block-start: 1px solid var(--color-border);
  }

  /* Beside the account row's chevron, in the row's aside slot. */
  .sign-in-mark {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    inline-size: 28px;
    block-size: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-danger);
    cursor: pointer;
  }

  .sign-in-mark:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .sign-in-mark:hover:not(:disabled) {
    background: var(--color-fill);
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
</style>
