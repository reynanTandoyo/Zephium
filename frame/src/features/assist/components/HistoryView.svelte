<script lang="ts">
  import { tick } from "svelte";
  import * as m from "$shared/i18n/messages";
  import { commands, type PageAssistPastV1, type WorkModelProvider } from "$shared/ipc/bindings";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import ProviderMark from "$shared/ui/ProviderMark";
  import { providerName } from "$domain/ai";
  import { getLocale } from "$shared/i18n/runtime";
  import type { AssistSession } from "../lib/assist-session.svelte";
  import { ago } from "../lib/format";
  import { ArrowLeft01Icon, Delete02Icon, PencilEdit02Icon } from "../lib/icons";
  // Only the history sheet uses these; imported by module like the panel's own set.
  import Edit02Icon from "@hugeicons/core-free-icons/Edit02Icon";
  import PinIcon from "@hugeicons/core-free-icons/PinIcon";
  import PinOffIcon from "@hugeicons/core-free-icons/PinOffIcon";
  import Search01Icon from "@hugeicons/core-free-icons/Search01Icon";

  let { session, onback }: { session: AssistSession; onback: () => void } = $props();

  /** The longest own title Rust keeps, in characters. */
  const MAX_TITLE = 60;

  $effect(() => {
    void session.history();
  });

  const now = Date.now();
  let query = $state("");
  /** The row being renamed, its draft, and the row whose delete waits for a second press. */
  let renaming = $state<string | null>(null);
  let draft = $state("");
  let armed = $state<string | null>(null);
  let field = $state<HTMLInputElement>();

  /** The app a conversation was answered by, when it is one this build knows. */
  function appOf(app: string): WorkModelProvider | null {
    // An unknown name has no entry in the provider table.
    return app && providerName(app as WorkModelProvider) ? (app as WorkModelProvider) : null;
  }

  const titleOf = (entry: PageAssistPastV1) => entry.title || m.assist_history_untitled();

  const rows = $derived.by(() => {
    const words = query.trim().toLocaleLowerCase();
    const all = session.past ?? [];
    const shown = words
      ? all.filter((entry) => {
          const app = appOf(entry.app ?? "");
          return `${titleOf(entry)} ${app ? providerName(app) : ""}`
            .toLocaleLowerCase()
            .includes(words);
        })
      : all;
    // Pinned first; otherwise Rust's order (newest first) stays.
    return [...shown].sort((a, b) => Number(b.pinned ?? false) - Number(a.pinned ?? false));
  });

  async function open(id: string) {
    if (await session.openPast(id)) onback();
  }

  async function fresh() {
    await session.newConversation();
    onback();
  }

  async function pin(entry: PageAssistPastV1) {
    const space = session.space;
    if (!space) return;
    const pinned = !(entry.pinned ?? false);
    const ok = await commands.pageAssistPin(space, entry.id, pinned).catch(() => false);
    if (ok) await session.history();
  }

  async function startRename(entry: PageAssistPastV1, trigger: HTMLElement | null) {
    armed = null;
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
    if (armed !== entry.id) {
      armed = entry.id;
      return;
    }
    armed = null;
    void session.deletePast(entry.id);
  }

  // An armed delete backs out on Escape (which then goes no further) and when
  // focus or a press lands outside its row.
  $effect(() => {
    if (!armed) return;
    const outside = (event: Event) => {
      if (!(event.target instanceof Element) || !event.target.closest(".row[data-armed]"))
        armed = null;
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return;
      event.stopPropagation();
      event.preventDefault();
      armed = null;
    };
    document.addEventListener("focusin", outside);
    document.addEventListener("pointerdown", outside);
    document.addEventListener("keydown", escape, true);
    return () => {
      document.removeEventListener("focusin", outside);
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("keydown", escape, true);
    };
  });
</script>

<section class="sheet" aria-label={m.assist_history()}>
  <header>
    <button type="button" class="back" onclick={onback}
      ><Icon icon={ArrowLeft01Icon} size={15} strokeWidth={1.9} />{m.assist_history()}</button
    >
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
  {#if session.past !== null}
    <p class="retention">{m.assist_history_retention()}</p>
  {/if}
  {#if session.past === null}
    <span class="sr-only" role="status">{m.panel_loading()}</span>
  {:else if session.past.length === 0}
    <p class="empty">{m.assist_history_empty()}</p>
  {:else if rows.length === 0}
    <p class="empty" role="status">{m.assist_history_empty_search()}</p>
  {:else}
    <ul class="rows">
      {#each rows as entry (entry.id)}
        {@const app = appOf(entry.app ?? "")}
        {@const pinned = entry.pinned ?? false}
        <li
          class="row"
          data-current={entry.id === session.conversation.id || undefined}
          data-pinned={pinned || undefined}
          data-armed={armed === entry.id || undefined}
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
            <button type="button" class="open" onclick={() => void open(entry.id)}>
              <span class="title">{titleOf(entry)}</span>
              <span class="meta">
                {#if app}<ProviderMark provider={app} size={12} />{/if}
                {#if entry.model}<span class="model">{entry.model}</span>{/if}
                <span class="when">{ago(entry.updated_ms ?? now, now, getLocale())}</span>
              </span>
            </button>
          {/if}
          <span class="actions">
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
              icon={Edit02Icon}
              size={14}
              buttonSize={26}
              label={m.assist_history_rename()}
              onclick={(event) => void startRename(entry, event.currentTarget as HTMLElement)}
            />
            <IconButton
              class="delete"
              icon={Delete02Icon}
              size={14}
              buttonSize={26}
              active={armed === entry.id}
              label={m.assist_history_delete({ title: titleOf(entry) })}
              onclick={() => remove(entry)}
            />
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .sheet {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-block-size: 0;
    overflow: auto;
    padding: 0 10px 12px;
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
    font-size: 13px;
    font-weight: 550;
    cursor: default;
  }

  .back:hover {
    background: var(--color-fill-hover);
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
    font-size: 13px;
  }

  .empty {
    margin: 0;
    padding: 18px 8px;
    color: var(--color-muted);
    font-size: 13px;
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
    font-size: 12px;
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
    display: flex;
    flex: none;
    align-items: center;
  }

  /* The actions appear on hover and focus without taking or giving up space. */
  .actions :global(button) {
    opacity: 0;
  }

  .row:hover .actions :global(button),
  .row:focus-within .actions :global(button),
  .row[data-pinned] .actions :global(.pin),
  .row[data-armed] .actions :global(.delete) {
    opacity: 1;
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
    font-size: 13.5px;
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
    font-size: 13.5px;
    line-height: 18px;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: 5px;
    max-inline-size: 100%;
    color: var(--color-faint);
    font-size: 11.5px;
    line-height: 16px;
  }

  .model {
    flex: 0 1 auto;
  }

  .when {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
</style>
