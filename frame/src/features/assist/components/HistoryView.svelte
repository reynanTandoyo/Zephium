<script lang="ts">
  import { tick, untrack } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { commands, type PageAssistPastV1, type WorkModelProvider } from "$shared/ipc/bindings";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import ProviderMark from "$shared/ui/ProviderMark";
  import SegmentedControl from "$shared/ui/SegmentedControl";
  import { tooltip } from "$shared/ui/Tooltip";
  import { providerName } from "$domain/ai";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { chatAge } from "../lib/format";
  import { TwoStep } from "../lib/two-step.svelte";
  import {
    Archive01Icon,
    ArchiveArrowUpIcon,
    ArrowLeft01Icon,
    Delete02Icon,
    PencilEdit02Icon,
  } from "../lib/icons";
  // Only the history sheet uses these; imported by module like the panel's own set.
  import Edit02Icon from "@hugeicons/core-free-icons/Edit02Icon";
  import PinIcon from "@hugeicons/core-free-icons/PinIcon";
  import PinOffIcon from "@hugeicons/core-free-icons/PinOffIcon";
  import Search01Icon from "@hugeicons/core-free-icons/Search01Icon";

  let {
    session,
    onback,
    docked = false,
  }: {
    session: AssistSession;
    onback: () => void;
    /** Shown beside the chat (Ask in full, T-793): a column, not a sheet to go back from. */
    docked?: boolean;
  } = $props();

  /** The longest own title Rust keeps, in characters. */
  const MAX_TITLE = 60;

  // Read when shown, and again for another Space. Docked beside the chat it
  // stays open, so it also reads again when the chat changes, a chat tab comes
  // or goes, and an answer is done (a new chat gets its title then).
  const chat = $derived(session.conversation.id);
  const settled = $derived(!session.busy);
  $effect(() => {
    void session.space;
    if (docked) {
      void chat;
      void settled;
      void session.tabs;
    }
    untrack(() => void session.history());
  });

  // The ages move on while the sheet is open.
  let now = $state(Date.now());
  $effect(() => {
    const clock = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(clock);
  });
  let query = $state("");
  /** The open chats, or the archived ones (T-792). */
  let shelf = $state<"chats" | "archived">("chats");
  /** The row being renamed and its draft. */
  let renaming = $state<string | null>(null);
  let draft = $state("");
  let field = $state<HTMLInputElement>();
  /** The row whose delete waits for a second press (shared with the start view). */
  const deleting = new TwoStep(".row[data-armed]");
  $effect(() => deleting.watch());
  const shelves = [
    { value: "chats", label: m.assist_history_filter_chats() },
    { value: "archived", label: m.assist_history_filter_archived() },
  ];

  /** The app a conversation was answered by, when it is one this build knows. */
  function appOf(app: string): WorkModelProvider | null {
    // An unknown name has no entry in the provider table.
    return app && providerName(app as WorkModelProvider) ? (app as WorkModelProvider) : null;
  }

  const titleOf = (entry: PageAssistPastV1) => entry.title || m.assist_history_untitled();

  /** The chats on the chosen shelf, before the search. */
  const kept = $derived(
    (session.past ?? []).filter((entry) => Boolean(entry.archived) === (shelf === "archived")),
  );

  const rows = $derived.by(() => {
    const words = query.trim().toLocaleLowerCase();
    const all = kept;
    const shown = words
      ? all.filter((entry) => {
          const app = appOf(entry.app ?? "");
          return `${titleOf(entry)} ${app ? providerName(app) : ""}`
            .toLocaleLowerCase()
            .includes(words);
        })
      : all;
    // Pinned first; otherwise Rust's order (newest first) stays. The archive
    // keeps Rust's order: a pin does not lift an archived chat.
    if (shelf === "archived") return shown;
    return [...shown].sort((a, b) => Number(b.pinned ?? false) - Number(a.pinned ?? false));
  });

  async function open(id: string) {
    if ((await session.openPast(id)) && !docked) onback();
  }

  async function fresh() {
    await session.newConversation();
    if (!docked) onback();
  }

  async function pin(entry: PageAssistPastV1) {
    const space = session.space;
    if (!space) return;
    const pinned = !(entry.pinned ?? false);
    const ok = await commands.pageAssistPin(space, entry.id, pinned).catch(() => false);
    if (ok) await session.history();
  }

  async function startRename(entry: PageAssistPastV1, trigger: HTMLElement | null) {
    deleting.disarm();
    renaming = entry.id;
    draft = Array.from(entry.title).slice(0, MAX_TITLE).join("");
    returnTo = trigger;
    await tick();
    field?.focus();
    field?.select();
  }

  /** Where focus goes back to when the inline edit closes. */
  let returnTo: HTMLElement | null = null;

  async function stopRename() {
    renaming = null;
    await tick();
    returnTo?.focus();
    returnTo = null;
  }

  async function saveRename(entry: PageAssistPastV1) {
    const space = session.space;
    const title = draft.trim();
    if (!space || !title || title === entry.title) return stopRename();
    const ok = await commands.pageAssistRename(space, entry.id, title).catch(() => false);
    if (ok) await session.history();
    await stopRename();
  }

  function renameKey(event: KeyboardEvent, entry: PageAssistPastV1) {
    if (event.isComposing) return;
    if (event.key === "Enter") {
      event.preventDefault();
      void saveRename(entry);
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      void stopRename();
    }
  }

  function remove(entry: PageAssistPastV1) {
    if (deleting.press(entry.id)) void session.deletePast(entry.id);
  }

  /** Archiving waits for Rust's yes; the row leaves when the list is read again. */
  function archive(entry: PageAssistPastV1) {
    deleting.disarm();
    void session.archive(entry.id, true, entry.title);
  }

  function unarchive(entry: PageAssistPastV1) {
    deleting.disarm();
    void session.archive(entry.id, false);
  }
</script>

<section class="sheet" aria-label={m.assist_history()} data-docked={docked || undefined}>
  <header>
    {#if docked}<h2 class="heading">{m.assist_history()}</h2>{:else}<button
        type="button"
        class="back"
        onclick={onback}
        ><Icon icon={ArrowLeft01Icon} size={15} strokeWidth={1.9} />{m.assist_history()}</button
      >{/if}
    <IconButton
      icon={PencilEdit02Icon}
      size={15}
      buttonSize={28}
      label={m.assist_new()}
      onclick={() => void fresh()}
    />
  </header>
  <label class="search">
    <Icon icon={Search01Icon} size={14} strokeWidth={1.8} />
    <input
      type="search"
      bind:value={query}
      placeholder={m.assist_history_search()}
      aria-label={m.assist_history_search()}
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  <div class="shelf">
    <SegmentedControl
      label={m.assist_history_filter()}
      size="compact"
      full
      options={shelves}
      value={shelf}
      onchange={(value) => {
        deleting.disarm();
        shelf = value === "archived" ? "archived" : "chats";
      }}
    />
  </div>
  {#if session.past !== null}
    <p class="retention">{m.assist_history_retention()}</p>
  {/if}
  {#if session.past === null}
    <span class="sr-only" role="status">{m.panel_loading()}</span>
  {:else if kept.length === 0}
    <p class="empty">
      {shelf === "archived" ? m.assist_history_archived_empty() : m.assist_history_empty()}
    </p>
  {:else if rows.length === 0}
    <p class="empty" role="status">{m.assist_history_empty_search()}</p>
  {:else}
    <ul class="rows">
      {#each rows as entry (entry.id)}
        {@const app = appOf(entry.app ?? "")}
        {@const archived = shelf === "archived"}
        {@const pinned = !archived && (entry.pinned ?? false)}
        {@const armed = deleting.armed === entry.id}
        {@const age = chatAge(entry.updated_ms ?? now, now)}
        <li
          class="row"
          data-current={entry.id === session.conversation.id || undefined}
          data-pinned={pinned || undefined}
          data-archived={archived || undefined}
          data-armed={armed || undefined}
        >
          {#if renaming === entry.id}
            <input
              class="rename"
              bind:this={field}
              bind:value={draft}
              maxlength={MAX_TITLE}
              aria-label={m.assist_history_rename_label()}
              onkeydown={(event) => renameKey(event, entry)}
              onblur={() => void stopRename()}
            />
          {:else}
            <button
              type="button"
              class="open"
              title={titleOf(entry)}
              onclick={() => void open(entry.id)}
            >
              <span class="title">{titleOf(entry)}</span>
              <span class="meta">
                {#if app}<ProviderMark provider={app} size={12} />{/if}
                {#if entry.model}<span class="model">{entry.model}</span>{/if}
                <time class="when" datetime={age.iso || undefined} use:tooltip={{ label: age.full }}
                  >{age.short}</time
                >
              </span>
            </button>
          {/if}
          <span class="actions">
            {#if archived}
              <IconButton
                class="unarchive"
                icon={ArchiveArrowUpIcon}
                size={14}
                buttonSize={26}
                tip={false}
                label={m.assist_history_unarchive({ title: titleOf(entry) })}
                onclick={() => unarchive(entry)}
              />
            {:else}
              <IconButton
                class="pin"
                icon={pinned ? PinOffIcon : PinIcon}
                size={14}
                buttonSize={26}
                active={pinned}
                label={pinned ? m.assist_history_unpin() : m.assist_history_pin()}
                onclick={() => void pin(entry)}
              />
              <IconButton
                class="edit"
                icon={Edit02Icon}
                size={14}
                buttonSize={26}
                label={m.assist_history_rename()}
                onclick={(event) => void startRename(entry, event.currentTarget as HTMLElement)}
              />
              <IconButton
                class="archive"
                icon={Archive01Icon}
                size={14}
                buttonSize={26}
                tip={false}
                label={m.assist_history_archive({ title: titleOf(entry) })}
                onclick={() => archive(entry)}
              />
            {/if}
            <IconButton
              class="delete"
              icon={Delete02Icon}
              size={14}
              buttonSize={26}
              tip={false}
              label={armed
                ? m.assist_history_delete_confirm({ title: titleOf(entry) })
                : m.assist_history_delete({ title: titleOf(entry) })}
              onclick={() => remove(entry)}
            />
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  /* The history follows the text size like the rest of the panel (T-804,
     DEC-092): at the default 13 these are the sizes it always had (13.5px
     titles, 11.5px details); at 18 a row's two lines still fit its 44px. */
  .sheet {
    --history-title: calc(var(--text-body) + 0.5px);

    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
    overflow: auto;
    padding: 0 calc(10px + var(--assist-inset, 0px)) 12px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 0 6px;
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    block-size: 28px;
    padding: 0 10px 0 6px;
    border: 0;
    border-radius: var(--radius-capsule);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-body);
    font-weight: 550;
    cursor: default;
  }

  .back:hover {
    background: var(--color-fill-hover);
  }

  /* The column's title stands where the sheet's back button does, in the same box. */
  .heading {
    display: flex;
    align-items: center;
    block-size: 28px;
    margin: 0;
    padding: 0 10px 0 6px;
    color: var(--color-text);
    font-size: var(--text-body);
    font-weight: 550;
  }

  .back:focus-visible {
    outline: 2px solid var(--color-ring);
  }

  .search {
    display: flex;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    block-size: 30px;
    margin: 0 2px 4px;
    padding: 0 10px;
    border-radius: var(--radius-inset);
    background: var(--color-fill);
    box-shadow: inset 0 0 0 0.5px var(--color-border);
    color: var(--color-muted);
  }

  .search:focus-within {
    box-shadow: inset 0 0 0 1.5px var(--color-ring);
  }

  .search input {
    flex: 1;
    min-inline-size: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-body);
  }

  .shelf {
    margin: 0 2px 4px;
  }

  .empty {
    margin: 0;
    padding: 18px 8px;
    color: var(--color-muted);
    font-size: var(--text-body);
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .retention {
    margin: 6px 8px 12px;
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  /* One fixed height in every state: normal, hover, renaming, pinned, armed. */
  .row {
    display: flex;
    align-items: center;
    gap: 2px;
    box-sizing: border-box;
    block-size: 48px;
    padding-inline-end: 4px;
    border-radius: var(--radius-row);
    transition: background-color var(--motion-instant) var(--ease-smooth);
  }

  .row:hover,
  .row:focus-within {
    background: var(--row-hover);
  }

  .row[data-current] {
    background: var(--row-active);
  }

  .actions {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
  }

  /* Pin and Rename appear on hover and focus over the end of the title, which
     makes room by ending earlier; at rest the title has that space (T-1238).
     Archive, Unarchive and Delete are always there, quiet (T-792). */
  .actions :global(:is(.pin, .edit)) {
    position: absolute;
    inset-block-start: 0;
    inset-inline-end: 100%;
    opacity: 0;
  }

  .actions :global(.edit) {
    inset-inline-end: calc(100% + 26px);
  }

  .row:hover .actions :global(:is(.pin, .edit)),
  .row:focus-within .actions :global(:is(.pin, .edit)),
  .row[data-pinned] .actions :global(.pin) {
    opacity: 1;
  }

  .actions :global(:is(.archive, .unarchive, .delete)) {
    color: var(--color-faint);
  }

  .actions :global(:is(.archive, .unarchive, .delete):is(:hover, :focus-visible)) {
    color: var(--color-text);
  }

  .row[data-pinned] .actions :global(.pin) {
    color: var(--color-accent);
  }

  .row[data-armed] .actions :global(.delete) {
    color: var(--color-danger);
  }

  .open,
  .rename {
    flex: 1;
    min-inline-size: 0;
    box-sizing: border-box;
    block-size: 44px;
  }

  .open {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    padding: 0 6px 0 10px;
    border: 0;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    text-align: start;
    cursor: default;
  }

  .open:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
    border-radius: var(--radius-row);
  }

  .row[data-pinned] .open {
    padding-inline-end: 32px;
  }

  .row:not([data-archived]):hover .open,
  .row:not([data-archived]):focus-within .open {
    padding-inline-end: 58px;
  }

  .rename {
    margin-inline-start: 4px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-inset);
    outline: 0;
    background: var(--color-fill);
    box-shadow: inset 0 0 0 1.5px var(--color-ring);
    color: var(--color-text);
    font: inherit;
    font-size: var(--history-title);
  }

  .title,
  .model {
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    max-inline-size: 100%;
    font-size: var(--history-title);
    line-height: calc(1em + 4.5px);
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 5px;
    max-inline-size: 100%;
    color: var(--color-faint);
    font-size: calc(var(--text-label) - 0.5px);
    line-height: calc(1em + 4.5px);
  }

  .model {
    flex: 0 1 auto;
  }

  .when {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
</style>
