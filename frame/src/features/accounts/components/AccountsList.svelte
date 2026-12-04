<!--
  Settings > Accounts (T-234): every mail and calendar account in one list,
  Google, Microsoft and password mailboxes alike, a Mail and a Calendar switch
  on each. Switching a half off removes just that half from this computer (a
  confirmation covers the row, so the list never moves); switching one on for
  a Google or Microsoft account signs in again for the missing half. "Add
  account" swaps the list for the shared form inside the same container.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { AccountDirectory, canAddCalendar, canAddMail } from "$domain/accounts";
  import type { AccountEntry, EntryKind } from "$domain/accounts";
  import type { AddedAccounts, SetupOptions } from "$domain/account-setup";
  import { preferences } from "$domain/preferences";
  import Button from "$shared/ui/Button";
  import Switch from "$shared/ui/Switch";
  import { faultText } from "../lib/text";
  import AddAccountForm from "./AddAccountForm.svelte";

  const directory = new AccountDirectory();
  onMount(() => {
    void directory.start();
    return () => directory.dispose();
  });

  const mailOn = $derived(preferences.enabled("mail"));
  const calendarOn = $derived(preferences.enabled("calendar"));

  type Confirm = { key: string; half: "mail" | "calendar" | "all" };
  let confirming = $state<Confirm | null>(null);
  let adding = $state<SetupOptions | null>(null);
  let notice = $state<string | null>(null);
  /** A switch holds its own position; a refused or cancelled change re-reads the truth. */
  let revision = $state(0);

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

  const meta = (entry: AccountEntry) =>
    entry.address ? `${kindLabel(entry.kind)} · ${entry.address}` : kindLabel(entry.kind);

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
  }

  const confirmText = (entry: AccountEntry, half: Confirm["half"]) =>
    half === "mail"
      ? m.accounts_confirm_mail({ name: entry.name })
      : half === "calendar"
        ? m.accounts_confirm_calendar({ name: entry.name })
        : m.accounts_confirm_all({ name: entry.name });

  function added(result: AddedAccounts) {
    adding = null;
    notice = result.calendarFailure ? null : m.accounts_added();
    void directory.load();
  }

  const fault = $derived(directory.changeFault ?? directory.mailFault ?? directory.calendarFault);
</script>

<div class="accounts">
  {#if adding || (directory.state === "ready" && directory.entries.length === 0 && !directory.mailFault && !directory.calendarFault)}
    <AddAccountForm
      embedded
      colourSeed={directory.entries.length}
      options={adding ?? { focus: "any" }}
      onadded={added}
      oncancel={directory.entries.length > 0 || adding ? () => (adding = null) : undefined}
    />
  {:else if directory.state === "idle" || directory.state === "loading"}
    <p class="note" role="status">{m.accounts_loading()}</p>
  {:else if directory.state === "failed"}
    <div class="note" role="alert">
      <p>{m.accounts_read_failed()}</p>
      <Button onclick={() => void directory.load()}>{m.mail_retry()}</Button>
    </div>
  {:else}
    <ul class="list">
      {#each directory.entries as entry (entry.key)}
        <li class="entry" data-kind={entry.kind}>
          <div class="who">
            <strong>{entry.name}</strong>
            <span class="meta">{meta(entry)}</span>
          </div>
          <div class="switches">
            {#key revision}
              {#if mailOn}
                <Switch
                  label={m.accounts_mail()}
                  checked={entry.mail !== null}
                  disabled={directory.changing || (entry.mail === null && !canAddMail(entry))}
                  onchange={(on) => toggleMail(entry, on)}
                />
              {/if}
              {#if calendarOn}
                <Switch
                  label={m.accounts_calendar()}
                  checked={entry.calendar !== null}
                  disabled={directory.changing ||
                    (entry.calendar === null && !canAddCalendar(entry))}
                  onchange={(on) => toggleCalendar(entry, on)}
                />
              {/if}
            {/key}
            <Button
              variant="ghost"
              size="compact"
              disabled={directory.changing}
              onclick={() => (confirming = { key: entry.key, half: "all" })}
            >
              {m.accounts_remove()}
            </Button>
          </div>
          {#if confirming?.key === entry.key}
            {@const choice = confirming}
            <div class="confirm" role="alertdialog" aria-label={m.accounts_remove()}>
              <p>{confirmText(entry, choice.half)}</p>
              <div class="actions">
                <Button
                  variant="danger"
                  size="compact"
                  pending={directory.changing}
                  onclick={() => void confirmed(entry, choice)}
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
        </li>
      {/each}
    </ul>
    <!-- Always there, so a message arriving never moves the button under it. -->
    <p class="status" role="status" aria-live="polite">
      {#if fault}{m.accounts_problem({ reason: faultText(fault) })}{:else if notice}{notice}{/if}
    </p>
    <div class="footer">
      <Button
        variant="primary"
        disabled={directory.changing}
        onclick={() => (adding = { focus: "any" })}
      >
        {m.accounts_add()}
      </Button>
    </div>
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
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entry {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    box-sizing: border-box;
    min-block-size: 72px;
    padding: 8px 12px;
    border-radius: var(--radius-row);
    background: var(--color-fill);
  }

  .who {
    display: grid;
    flex: 1 1 180px;
    min-inline-size: 0;
  }

  strong {
    overflow: hidden;
    font-size: var(--text-body);
    font-weight: 600;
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

  .switches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
  }

  /* Covers its row exactly: the row and the rows after it keep their rectangles. */
  .confirm {
    position: absolute;
    inset: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    box-sizing: border-box;
    padding: 6px 12px;
    overflow: auto;
    border-radius: inherit;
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

  .footer {
    display: flex;
  }

  .note {
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-label);
    line-height: 1.5;
  }
</style>
