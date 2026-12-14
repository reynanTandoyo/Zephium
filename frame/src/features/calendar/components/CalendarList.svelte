<!--
  The calendars, grouped by account, each with its colour and a visibility
  checkbox. The checkbox follows what native says: a refused change snaps back.
-->
<script lang="ts">
  import {
    ArrowDown01Icon,
    ArrowRight01Icon,
    LockIcon,
    PaintBrush01Icon,
  } from "@hugeicons/core-free-icons";
  import IconButton from "$shared/ui/IconButton";
  import * as m from "$shared/i18n/messages";
  import Icon from "$shared/ui/Icon";
  import {
    ContextMenu,
    contextMenuTrigger,
    type MenuAction,
    type MenuEntry,
  } from "$shared/ui/Menu";
  import { tooltip } from "$shared/ui/Tooltip";
  import { calendar, calendarFold } from "$domain/calendar";
  import type { CalendarFault } from "$domain/calendar";
  import type { CalendarAccountV1, CalendarV1 } from "$shared/ipc/bindings";
  import { SignInAgain, type RetryResult } from "$features/accounts";
  import { faultText, safeColor } from "../lib/format";
  import { calendarMenu } from "../lib/menus";

  let {
    onlook,
    onpassword,
  }: {
    onlook?: (id: string) => void;
    /** "Sign in again" on a CalDAV account: open where its password is typed (T-779). */
    onpassword?: (account: CalendarAccountV1) => void;
  } = $props();

  let fault = $state<CalendarFault | null>(null);

  const groups = $derived(
    calendar
      .accounts()
      .map((account) => ({
        account,
        calendars: calendar.calendars().filter((entry) => entry.account_id === account.id),
      }))
      .filter((group) => group.calendars.length > 0),
  );

  const refused = $derived(calendar.signInFailed());

  /** "Try again": every calendar is read again with what is stored, nothing changes. */
  async function retrySignIn(accountId: string): Promise<RetryResult> {
    const result = await calendar.sync();
    if (!result.ok) return { ok: false, reason: faultText(result.error) };
    // The lists were read back with the sync: the mark says what the server said.
    return calendar.signInFailed().includes(accountId)
      ? { ok: false, reason: faultText("unauthorized") }
      : { ok: true };
  }

  function listId(accountId: string): string {
    return `calendar-account-list-${accountId}`;
  }

  async function toggle(event: Event, id: string, visible: boolean) {
    const box = event.currentTarget as HTMLInputElement;
    fault = null;
    const result = await calendar.setVisible(id, visible);
    if (!result.ok) {
      fault = result.error;
      box.checked = !visible;
    }
  }

  let contextMenu = $state<ContextMenu | null>(null);
  let contextEntry = $state<CalendarV1 | null>(null);
  let contextLabel = $state("");
  let contextActions = $state<MenuAction[]>([]);
  let contextEntries = $state<MenuEntry[]>([]);

  function openCalendarMenu(event: MouseEvent | KeyboardEvent, entry: CalendarV1) {
    contextEntry = entry;
    const built = calendarMenu({
      visible: entry.visible,
      others: calendar.calendars().length > 1,
    });
    contextLabel = entry.name;
    contextActions = built.actions;
    contextEntries = built.entries;
    contextMenu?.open(event);
  }

  async function showOnly(targetId: string) {
    fault = null;
    for (const entry of calendar.calendars()) {
      const want = entry.id === targetId;
      if (entry.visible === want) continue;
      const result = await calendar.setVisible(entry.id, want);
      if (!result.ok) {
        fault = result.error;
        return;
      }
    }
  }

  async function toggleFromMenu(entry: CalendarV1) {
    fault = null;
    const result = await calendar.setVisible(entry.id, !entry.visible);
    if (!result.ok) fault = result.error;
  }

  function contextChose(id: string) {
    const entry = contextEntry;
    if (!entry) return;
    if (id === "only") void showOnly(entry.id);
    else if (id === "toggle") void toggleFromMenu(entry);
    else if (id === "look") onlook?.(entry.id);
    else if (id === "sync") void calendar.sync();
  }
</script>

<section class="calendars" aria-label={m.calendar_calendars()}>
  <h2>{m.calendar_calendars()}</h2>
  {#each groups as group (group.account.id)}
    {@const collapsed = calendarFold.isCollapsed(group.account.id)}
    <div class="group">
      <h3>
        <button
          type="button"
          class="account-toggle"
          aria-expanded={!collapsed}
          aria-controls={listId(group.account.id)}
          aria-label={collapsed
            ? m.calendar_account_expand({ name: group.account.name })
            : m.calendar_account_collapse({ name: group.account.name })}
          onclick={() => calendarFold.toggle(group.account.id)}
        >
          <span class="chevron" aria-hidden="true">
            <Icon icon={collapsed ? ArrowRight01Icon : ArrowDown01Icon} size={12} />
          </span>
          <span class="account-name">{group.account.name}</span>
        </button>
      </h3>
      {#if refused.includes(group.account.id)}
        <!-- The server refused the sign-in: the way out sits beside the message (T-779). -->
        <div class="sign-in-failed">
          <SignInAgain
            calendar={group.account}
            name={group.account.name}
            message={m.calendar_sign_in_failed()}
            onretry={() => retrySignIn(group.account.id)}
            onpassword={group.account.kind === "caldav" && onpassword
              ? () => onpassword(group.account)
              : undefined}
            onsignedin={() => void calendar.refresh()}
          />
        </div>
      {/if}
      <ul id={listId(group.account.id)} hidden={collapsed}>
        {#each group.calendars as entry (entry.id)}
          <li
            style:--calendar-color={safeColor(entry.color)}
            data-calendar-id={entry.id}
            use:contextMenuTrigger={(event) => openCalendarMenu(event, entry)}
          >
            <label>
              <input
                type="checkbox"
                checked={entry.visible}
                disabled={calendar.busy() === "visibility"}
                onchange={(event) => void toggle(event, entry.id, event.currentTarget.checked)}
              />
              <span class="name">{entry.name}</span>
              {#if entry.read_only}
                <span class="lock" use:tooltip={{ label: m.calendar_read_only() }}>
                  <Icon icon={LockIcon} size={13} />
                  <span class="sr-only">{m.calendar_read_only()}</span>
                </span>
              {/if}
            </label>
            {#if onlook}
              <span class="look">
                <IconButton
                  icon={PaintBrush01Icon}
                  label={m.calendar_look_open({ name: entry.name })}
                  size={13}
                  buttonSize={24}
                  onclick={() => onlook(entry.id)}
                />
              </span>
            {/if}
          </li>
        {/each}
      </ul>
    </div>
  {/each}
  {#if fault}<p class="error" role="alert">{faultText(fault)}</p>{/if}
  <ContextMenu
    bind:this={contextMenu}
    label={contextLabel}
    actions={contextActions}
    entries={contextEntries}
    onselect={contextChose}
  />
</section>

<style>
  .calendars {
    display: grid;
    min-inline-size: 0;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    color: var(--color-text);
  }

  .group {
    min-inline-size: 0;
  }

  h2 {
    margin: 0;
    font-size: var(--text-label);
    font-weight: 600;
  }

  h3 {
    margin: 0 0 2px;
    font-size: var(--text-caption);
    font-weight: 500;
  }

  .account-toggle {
    display: flex;
    align-items: center;
    gap: 4px;
    inline-size: 100%;
    min-inline-size: 0;
    padding: 2px 0;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  .account-toggle:hover {
    color: var(--color-text);
  }

  .account-toggle:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .chevron {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: 14px;
    block-size: 14px;
  }

  .account-name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sign-in-failed {
    padding-block: 2px 6px;
    padding-inline: 18px 0;
    min-inline-size: 0;
  }

  ul {
    display: grid;
    min-inline-size: 0;
    grid-template-columns: minmax(0, 1fr);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ul[hidden] {
    display: none;
  }

  li {
    display: flex;
    align-items: center;
    min-inline-size: 0;
  }

  label {
    display: flex;
    align-items: center;
    min-inline-size: 0;
    gap: 8px;
    min-block-size: 28px;
    font-size: var(--text-label);
    cursor: pointer;
  }

  li > label {
    flex: 1;
  }

  /* The button keeps its place, so the row never shifts; it shows on hover or focus. */
  .look {
    flex: none;
    opacity: 0;
  }

  .look:focus-within {
    opacity: 1;
  }

  li:hover .look {
    opacity: 1;
  }

  input {
    flex: none;
    inline-size: 16px;
    block-size: 16px;
    margin: 0;
    accent-color: var(--calendar-color);
  }

  input:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  .name {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .lock {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: 16px;
    block-size: 16px;
    color: var(--color-faint);
  }

  .sr-only {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    margin: -1px;
    padding: 0;
    overflow: hidden;
    border: 0;
    white-space: nowrap;
    clip-path: inset(50%);
  }

  .error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--text-caption);
  }
</style>
