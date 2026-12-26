<!--
  The message list: one row per conversation, newest first, windowed so a
  long folder stays cheap. Rows are fixed height, which keeps the window a
  prefix sum. A row can be dragged to a folder.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import Archive01Icon from "@hugeicons/core-free-icons/Archive01Icon";
  import ArrowDown01Icon from "@hugeicons/core-free-icons/ArrowDown01Icon";
  import Attachment01Icon from "@hugeicons/core-free-icons/Attachment01Icon";
  import Cancel01Icon from "@hugeicons/core-free-icons/Cancel01Icon";
  import Delete02Icon from "@hugeicons/core-free-icons/Delete02Icon";
  import Flag01Icon from "@hugeicons/core-free-icons/Flag01Icon";
  import Folder01Icon from "@hugeicons/core-free-icons/Folder01Icon";
  import FolderAddIcon from "@hugeicons/core-free-icons/FolderAddIcon";
  import Mail01Icon from "@hugeicons/core-free-icons/Mail01Icon";
  import MailOpen01Icon from "@hugeicons/core-free-icons/MailOpen01Icon";
  import MoreHorizontalIcon from "@hugeicons/core-free-icons/MoreHorizontalIcon";
  import Tick02Icon from "@hugeicons/core-free-icons/Tick02Icon";
  import TickDouble02Icon from "@hugeicons/core-free-icons/TickDouble02Icon";
  import * as m from "$shared/i18n/messages";
  import {
    ALL_INBOXES,
    displayName,
    keepsThread,
    type MailListFilter,
    type MailRow,
    type MailStore,
    type MailThread,
  } from "$domain/mail";
  import { fonts } from "$domain/appearance";
  import { preferences } from "$domain/preferences";
  import { createVirtualWindow } from "$shared/lib/virtual-window.svelte";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import {
    ContextMenu,
    contextMenuTrigger,
    type MenuAction,
    type MenuEntry,
  } from "$shared/ui/Menu";
  import { messageMenu } from "../lib/menus";
  import { folderLabel, formatWhen, reasonText } from "../lib/text";

  let {
    store,
    onopen,
    onmenu,
    onsavesearch,
    aiRows = false,
    taskRows = false,
  }: {
    store: MailStore;
    onopen: (thread: MailThread, row?: MailRow) => void;
    /** A message menu entry was chosen; `rows` are the chosen messages it applies to. */
    onmenu?: (id: string, rows: MailRow[]) => void;
    /** AI is usable here: the message menu offers Ask AI (T-455). */
    aiRows?: boolean;
    /** A task can be added from a message (T-713): Mail knows its profile. */
    taskRows?: boolean;
    /** Save the search and filter as a sidebar folder (T-701); `anchor` is the button. */
    onsavesearch?: (anchor: HTMLElement) => void;
  } = $props();

  const filterOptions: { id: MailListFilter; label: () => string }[] = [
    { id: "all", label: m.mail_filter_all },
    { id: "unread", label: m.mail_filter_unread },
    { id: "flagged", label: m.mail_filter_flagged },
    { id: "attachments", label: m.mail_filter_attachments },
  ];

  // A row is three lines (name, subject, snippet) at 1.25 plus its padding and
  // gaps: 74px at the default size and taller as the interface size grows, so
  // no line is ever squeezed. The window below sums the same heights.
  const rowHeight = $derived.by(() => {
    const body = Number(fonts.canonicalFontSize(preferences.value("ui.font-size")));
    const label = 12 + (body - 13) / 2;
    return Math.max(74, Math.ceil(22 + 1.25 * (2 * body + label)));
  });
  // A sub-row inside an expanded conversation is two lines (sender + time, snippet).
  const SUB_LIST_PAD = 4;
  const subRowHeight = $derived.by(() => {
    const body = Number(fonts.canonicalFontSize(preferences.value("ui.font-size")));
    const label = 12 + (body - 13) / 2;
    return Math.max(48, Math.ceil(14 + 1.25 * (body + label)));
  });
  /** Only one conversation is expanded in the list at a time (T-942). */
  let expandedKey = $state<string | null>(null);
  const isExpanded = (thread: MailThread) => expandedKey === thread.key && thread.rows.length > 1;
  const itemHeight = (thread: MailThread) =>
    isExpanded(thread) ? rowHeight + SUB_LIST_PAD + thread.rows.length * subRowHeight : rowHeight;
  const threads = $derived.by(() => {
    // The search filter's unread and flagged choices narrow first (T-746).
    const searchFilter = store.searchFilter;
    const all = store.threads.filter((thread) => keepsThread(searchFilter, thread));
    const filter = store.listFilter;
    if (filter === "unread") return all.filter((thread) => thread.unread > 0);
    if (filter === "flagged") return all.filter((thread) => thread.flagged);
    if (filter === "attachments") return all.filter((thread) => thread.attachments);
    return all;
  });
  // Rows share one height unless a single conversation is expanded (T-410, T-942).
  let heightRun = { count: -1, height: -1, sub: -1, expanded: "" as string | null };
  let heightRow: number[] = [];
  const virtual = createVirtualWindow({
    heights: () => {
      const count = threads.length;
      const height = rowHeight;
      const sub = subRowHeight;
      const expanded = expandedKey;
      if (expanded === null) {
        if (
          heightRun.count !== count ||
          heightRun.height !== height ||
          heightRun.expanded !== null
        ) {
          heightRow = new Array<number>(count).fill(height);
          heightRun = { count, height, sub, expanded: null };
        }
        return heightRow;
      }
      heightRow = threads.map((thread) =>
        thread.key === expanded && thread.rows.length > 1
          ? height + SUB_LIST_PAD + thread.rows.length * sub
          : height,
      );
      heightRun = { count, height, sub, expanded };
      return heightRow;
    },
  });
  const slice = $derived(virtual.window);
  const visible = $derived(threads.slice(slice.first, slice.last));
  const openKey = $derived(store.open?.row.key ?? null);
  const combined = $derived(store.selection.account === ALL_INBOXES);
  const showStripe = $derived(combined && store.accounts.length >= 2);

  const isOpen = (thread: MailThread) => thread.rows.some((row) => row.key === openKey);
  // Chosen rows (T-359) share the open row's highlight. With nothing chosen the
  // open row stays highlighted, so a deselect never leaves the list blank.
  const lit = (thread: MailThread) =>
    store.selected.size > 0 ? store.selected.has(thread.key) : isOpen(thread);

  /** Keeps the keyboard-selected row visible, windowed or not. */
  export function reveal(thread: MailThread) {
    virtual.scrollToIndex(threads.indexOf(thread));
  }

  let listbox = $state<HTMLElement | null>(null);
  // A row that the keyboard moves to may be windowed out until the list scrolls;
  // it takes focus as soon as it is rendered.
  let pendingFocus: string | null = null;
  const rowElement = (key: string) =>
    listbox?.querySelector<HTMLElement>(`[data-thread="${CSS.escape(key)}"]`) ?? null;
  $effect(() => {
    if (pendingFocus === null || !visible.length) return;
    const row = rowElement(pendingFocus);
    if (row) {
      pendingFocus = null;
      row.focus();
    }
  });

  // Tick boxes (T-1250): the mouse's way to the same choice as Ctrl+click; the
  // keyboard has its own, so Tab still goes from mail to mail. The
  // first tick starts afresh, because the mail that is open counts as chosen.
  let ticking = $state(false);
  $effect(() => {
    if (store.selected.size === 0) ticking = false;
  });
  const choosing = $derived(store.selected.size > 1 || (ticking && store.selected.size > 0));
  const chosenSeen = $derived(store.selectedRows()[0]?.message.flags.seen ?? true);

  /** Ticking never opens a mail, so it stays unread. */
  function tick(event: MouseEvent, thread: MailThread) {
    if (!choosing) store.clearSelection();
    ticking = true;
    if (event.shiftKey) store.selectRange(thread);
    else store.toggleSelect(thread);
  }

  function endChoosing() {
    ticking = false;
    store.clearSelection();
  }

  function openChosenMenu(event: MouseEvent) {
    menuRows = store.selectedRows();
    const built = menuFor();
    menuActions = built.actions;
    menuEntries = built.entries;
    menuKeepsFocus = false;
    menu?.open(event);
  }

  function chosenKeys(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    endChoosing();
  }

  /** Click chooses: Ctrl or Cmd toggles a row, Shift takes a range, a plain click opens. */
  function choose(event: MouseEvent, thread: MailThread) {
    if (event.shiftKey || event.ctrlKey || event.metaKey) {
      event.preventDefault();
      if (event.shiftKey) store.selectRange(thread);
      else store.toggleSelect(thread);
      return;
    }
    ticking = false;
    store.selectOnly(thread);
    onopen(thread);
  }

  function selectAll() {
    const first = threads[0];
    const last = threads[threads.length - 1];
    if (!first || !last) return;
    store.selectOnly(first);
    store.selectRange(last);
  }

  function toggleExpand(thread: MailThread) {
    if (thread.rows.length <= 1) return;
    expandedKey = expandedKey === thread.key ? null : thread.key;
  }

  function chooseMessage(thread: MailThread, row: MailRow) {
    ticking = false;
    store.selectOnly(thread);
    onopen(thread, row);
  }

  /** Shift+arrow grows or shrinks the range from the anchor; Ctrl+A, Escape, and Right/Left fold. */
  function keys(event: KeyboardEvent) {
    if (event.altKey) return;
    const primary = event.ctrlKey || event.metaKey;
    if (event.key === "Escape" && store.selected.size > 0) {
      event.preventDefault();
      store.clearSelection();
      return;
    }
    if (primary && !event.shiftKey && event.key.toLowerCase() === "a") {
      event.preventDefault();
      selectAll();
      return;
    }
    if (!primary && !event.shiftKey && (event.key === "ArrowRight" || event.key === "ArrowLeft")) {
      const target = event.target instanceof Element ? event.target : null;
      const item = target?.closest<HTMLElement>("li[data-virtual-index]");
      const rowBtn = item?.querySelector<HTMLElement>("[data-thread]");
      const thread = threads.find((candidate) => candidate.key === rowBtn?.dataset.thread);
      if (!thread) return;
      if (event.key === "ArrowRight" && thread.rows.length > 1) {
        event.preventDefault();
        expandedKey = thread.key;
      } else if (event.key === "ArrowLeft" && expandedKey === thread.key) {
        event.preventDefault();
        expandedKey = null;
        if (target?.closest(".sub-list")) rowBtn?.focus();
      }
      return;
    }
    if (primary || !event.shiftKey) return;
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const focused =
      event.target instanceof Element ? event.target.closest<HTMLElement>("[data-thread]") : null;
    const from = threads.findIndex((thread) => thread.key === focused?.dataset.thread);
    const current = threads[from];
    if (!current) return;
    // A prevented key is skipped by MailPage's window shortcuts, so the arrow does not open mail.
    event.preventDefault();
    const step = event.key === "ArrowDown" ? 1 : -1;
    const target = threads[Math.min(threads.length - 1, Math.max(0, from + step))];
    if (!target) return;
    if (store.anchor === null) store.selectOnly(current);
    store.selectRange(target);
    pendingFocus = target.key;
    const row = rowElement(target.key);
    if (row) {
      pendingFocus = null;
      row.focus();
    } else {
      reveal(target);
    }
  }

  // The list position lives on the store so leaving Mail and coming back
  // opens the list where it was (T-343). A new folder or search starts at the
  // top; the offset is written back at most once per frame.
  const sourceKey = () => `${store.selection.account}\n${store.selection.folder}\n${store.query}`;
  let shownSource = untrack(sourceKey);
  let scroller: HTMLElement | null = null;
  $effect(() => {
    const source = sourceKey();
    if (source === shownSource) return;
    shownSource = source;
    expandedKey = null;
    store.listScroll = 0;
    if (scroller) scroller.scrollTop = 0;
  });

  function keepPosition(element: HTMLElement) {
    scroller = element;
    const saved = untrack(() => store.listScroll);
    if (saved > 0) element.scrollTop = saved;
    let frame = 0;
    let latest = element.scrollTop;
    const write = () => {
      frame = 0;
      store.listScroll = latest;
    };
    const onscroll = () => {
      latest = element.scrollTop;
      if (!frame) frame = requestAnimationFrame(write);
    };
    element.addEventListener("scroll", onscroll, { passive: true });
    return {
      destroy() {
        element.removeEventListener("scroll", onscroll);
        if (scroller === element) scroller = null;
        if (frame) {
          cancelAnimationFrame(frame);
          write();
        }
      },
    };
  }

  function nearEnd(event: Event) {
    const element = event.currentTarget as HTMLElement;
    if (element.scrollHeight - element.scrollTop - element.clientHeight < rowHeight * 6) {
      void store.loadMore();
    }
  }

  /**
   * Dragging a chosen row carries every chosen conversation (T-601); an unchosen
   * row carries only itself and leaves the choice alone. The drop side takes any list of keys.
   */
  function dragStart(event: DragEvent, thread: MailThread) {
    if (!event.dataTransfer) return;
    const dragged =
      store.selected.has(thread.key) && store.selected.size > 1
        ? store.selectedRows()
        : thread.rows;
    event.dataTransfer.setData(
      "application/x-zephium-mail",
      JSON.stringify(dragged.map((row) => row.key)),
    );
    event.dataTransfer.effectAllowed = "move";
  }

  // The message menu (T-363): right-click, the Menu key or Shift+F10 on a row. A
  // row that is not chosen becomes the only chosen one first, so the menu acts
  // on the rows it shows. The rows are kept when it opens, not read on choice.
  let menu = $state<ReturnType<typeof ContextMenu> | undefined>();
  let menuActions = $state.raw<MenuAction[]>([]);
  let menuEntries = $state.raw<MenuEntry[]>([]);
  let menuRows: MailRow[] = [];

  /** The message menu for the chosen rows; Move and Copy open their folders as submenus. */
  function menuFor(): { actions: MenuAction[]; entries: MenuEntry[] } {
    const chosen = store.selectedRows();
    const lead = chosen[0];
    const sameAccount = chosen.every((row) => row.account === lead?.account);
    const folderItems = (account: string, prefix: string, skip: string | null): MenuEntry[] =>
      store
        .foldersOf(account)
        .filter((folder) => folder.path !== skip)
        .map((folder): MenuEntry => ({
          kind: "item",
          id: `${prefix}${folder.path}`,
          label: folderLabel(folder),
          icon: Folder01Icon,
        }));
    const built = messageMenu({
      count: store.selected.size,
      flagged: lead?.message.flags.flagged ?? false,
      seen: lead?.message.flags.seen ?? true,
      sameAccount,
      ai: aiRows,
      calendar: preferences.value("calendar.enabled") !== "false",
      tasks: taskRows && preferences.value("tasks.enabled") !== "false",
    });
    return {
      actions: built.actions,
      entries: built.entries.map((entry): MenuEntry => {
        if (entry.kind !== "item" || !lead) return entry;
        if (entry.id === "message.move") {
          const targets = folderItems(lead.account, "message.move:", lead.folder);
          return targets.length
            ? { kind: "submenu", label: entry.label, icon: entry.icon, entries: targets }
            : { ...entry, disabled: true };
        }
        if (entry.id === "message.copy" && !entry.disabled) {
          const targets = folderItems(lead.account, "message.copy:", null);
          return targets.length
            ? { kind: "submenu", label: entry.label, icon: entry.icon, entries: targets }
            : { ...entry, disabled: true };
        }
        return entry;
      }),
    };
  }

  // An entry that moves focus itself (a reply draft, the source view) must keep it:
  // when the menu closes it would otherwise hand focus back to the row.
  let menuKeepsFocus = false;
  const movesFocus = (id: string) =>
    id === "message.view_source" ||
    id === "message.reply" ||
    id === "message.reply_all" ||
    id === "message.forward" ||
    id.startsWith("message.ask.");

  function openMenu(event: MouseEvent | KeyboardEvent, thread: MailThread) {
    if (!store.selected.has(thread.key)) store.selectOnly(thread);
    menuRows = store.selectedRows();
    const built = menuFor();
    menuActions = built.actions;
    menuEntries = built.entries;
    menuKeepsFocus = false;
    menu?.open(event);
  }

  function menuChose(id: string) {
    menuKeepsFocus = movesFocus(id);
    onmenu?.(id, menuRows);
  }

  // In Sent and Drafts every message is from the person, so a row names whom
  // it goes to instead. Search results mix folders and keep the sender.
  function who(row: MailRow) {
    const role = store.searching
      ? undefined
      : store.folders?.[row.account]?.find((folder) => folder.path === row.folder)?.role;
    if (role !== "sent" && role !== "drafts") {
      return displayName(row.message.from[0]) || m.mail_no_sender();
    }
    const names = [...row.message.to, ...row.message.cc].map(displayName).join(", ");
    return `${m.mail_to()} ${names || "—"}`;
  }
  const colourOf = (account: string) => store.account(account)?.colour ?? "transparent";
</script>

<div class="list" role="region" aria-label={m.mail_list()}>
  <div class="head">
    <div class="filters" role="group" aria-label={m.mail_list()} inert={choosing}>
      {#each filterOptions as opt (opt.id)}
        <button
          type="button"
          class="filter-chip"
          aria-pressed={store.listFilter === opt.id}
          onclick={() => (store.listFilter = opt.id)}
        >
          {opt.label()}
        </button>
      {/each}
      <!-- Always there and one line, so the row never moves (DEC-022): says a
         server search is still reading folders until the last one answered (T-777). -->
      <span class="search-progress" role="status">
        {#if store.searchProgress}
          {m.mail_search_progress({
            done: store.searchProgress.done,
            total: store.searchProgress.total,
          })}
        {/if}
      </span>
      {#if onsavesearch}
        <!-- Always there, so the row never moves; usable once something is chosen (DEC-022). -->
        <span class="save-search">
          <IconButton
            icon={FolderAddIcon}
            label={m.mail_saved_search_save()}
            size={14}
            disabled={!store.canSaveSearch}
            onclick={(event: MouseEvent) => onsavesearch(event.currentTarget as HTMLElement)}
          />
        </span>
      {/if}
    </div>
    {#if choosing}
      <!-- Over the filters, which keep their place beneath: nothing moves (DEC-022). -->
      <div
        class="chosen"
        role="toolbar"
        tabindex="-1"
        aria-label={m.mail_actions()}
        onkeydown={chosenKeys}
      >
        <IconButton
          icon={Cancel01Icon}
          label={m.mail_chosen_end()}
          size={14}
          onclick={endChoosing}
        />
        <span class="chosen-count" role="status"
          >{m.mail_chosen_count({ count: store.selected.size })}</span
        >
        <IconButton
          icon={TickDouble02Icon}
          label={m.mail_chosen_all()}
          size={15}
          onclick={() => {
            selectAll();
            ticking = true;
          }}
        />
        <IconButton
          icon={chosenSeen ? Mail01Icon : MailOpen01Icon}
          label={chosenSeen ? m.mail_action_mark_unread() : m.mail_action_mark_read()}
          size={15}
          onclick={() => onmenu?.("message.toggle_read", store.selectedRows())}
        />
        <IconButton
          icon={Archive01Icon}
          label={m.mail_action_archive()}
          size={15}
          onclick={() => onmenu?.("message.archive", store.selectedRows())}
        />
        <IconButton
          icon={Delete02Icon}
          label={m.mail_action_delete()}
          size={15}
          onclick={() => onmenu?.("message.delete", store.selectedRows())}
        />
        <IconButton
          icon={MoreHorizontalIcon}
          label={m.mail_chosen_more()}
          size={15}
          onclick={openChosenMenu}
        />
      </div>
    {/if}
  </div>
  {#if store.fromCache}
    <p class="banner" role="status">{m.mail_offline_cache()}</p>
  {:else if store.listState === "ready" && store.listError}
    <!-- A source that failed while others answered is a partial list, not offline (T-760). -->
    <p class="banner" role="status">
      {m.mail_list_partial({ reason: reasonText(store.listError) })}
    </p>
  {/if}
  {#if store.listState === "failed"}
    <div class="state" role="alert">
      <p>{m.mail_list_failed({ reason: reasonText(store.listError ?? "internal") })}</p>
      <Button onclick={() => void store.loadList()}>{m.mail_retry()}</Button>
    </div>
  {:else if store.listState === "loading" && !threads.length}
    <p class="state" role="status">{m.mail_loading()}</p>
  {:else if !threads.length}
    <p class="state" role="status">
      {store.searching ? m.mail_search_empty() : m.mail_empty_folder()}
    </p>
  {:else}
    <div class="scroll" use:virtual.attach use:keepPosition onscroll={nearEnd}>
      <ul
        role="listbox"
        aria-label={m.mail_list()}
        aria-multiselectable="true"
        bind:this={listbox}
        onkeydown={keys}
        style:padding-block-start={`${slice.before}px`}
        style:padding-block-end={`${slice.after}px`}
      >
        {#each visible as thread, offset (thread.key)}
          {@const message = thread.latest.message}
          {@const unread = thread.unread > 0}
          {@const pending = thread.rows.some((row) => store.isPending(row.key))}
          {@const selected = lit(thread)}
          {@const multi = thread.rows.length > 1}
          {@const expanded = isExpanded(thread)}
          <li
            role="option"
            aria-selected={selected}
            data-virtual-index={slice.first + offset}
            data-expanded={expanded || undefined}
            data-choosing={choosing || undefined}
            style:block-size={`${itemHeight(thread)}px`}
          >
            <div class="row-head" style:block-size={`${rowHeight - 5}px`}>
              <button
                type="button"
                class="row"
                class:unread
                class:pending
                aria-busy={pending || undefined}
                draggable="true"
                data-thread={thread.key}
                onclick={(event) => choose(event, thread)}
                ondragstart={(event) => dragStart(event, thread)}
                use:contextMenuTrigger={(event) => openMenu(event, thread)}
              >
                <span
                  class="rail"
                  style:background={showStripe ? colourOf(thread.latest.account) : "transparent"}
                  aria-hidden="true"
                ></span>
                <span class="top" class:has-thread={multi}>
                  <span class="from">{who(thread.latest)}</span>
                  {#if unread}<span class="mark" role="img" aria-label={m.mail_unread()}
                    ></span>{/if}
                  <time class="when">{formatWhen(message.date)}</time>
                </span>
                <span class="subject">{thread.subject || m.mail_no_subject()}</span>
                <span class="bottom">
                  <span class="snippet">{message.snippet}</span>
                  {#if thread.attachments}<span
                      class="icon"
                      role="img"
                      aria-label={m.mail_has_attachment()}
                      ><Icon icon={Attachment01Icon} size={14} /></span
                    >{/if}
                  {#if thread.flagged}<span
                      class="icon flag"
                      role="img"
                      aria-label={m.mail_flagged()}><Icon icon={Flag01Icon} size={14} /></span
                    >{/if}
                </span>
              </button>
              <button
                type="button"
                class="tick"
                role="checkbox"
                tabindex="-1"
                aria-checked={choosing && store.selected.has(thread.key)}
                aria-label={m.mail_chosen_tick({
                  subject: thread.subject || m.mail_no_subject(),
                })}
                onclick={(event) => tick(event, thread)}
              >
                <span class="box" aria-hidden="true"><Icon icon={Tick02Icon} size={12} /></span>
              </button>
              {#if multi}
                <button
                  type="button"
                  class="thread-toggle"
                  aria-expanded={expanded}
                  aria-label={m.mail_thread_count({ count: thread.rows.length })}
                  title={m.mail_thread_count({ count: thread.rows.length })}
                  onclick={() => toggleExpand(thread)}
                >
                  <span class="thread-count">{thread.rows.length}</span>
                  <span class="chevron" aria-hidden="true">
                    <Icon icon={ArrowDown01Icon} size={12} />
                  </span>
                </button>
              {/if}
            </div>
            {#if expanded}
              <ul
                class="sub-list"
                role="group"
                aria-label={m.mail_thread_count({ count: thread.rows.length })}
              >
                {#each thread.rows.toReversed() as row (row.key)}
                  {@const rowUnread = !row.message.flags.seen}
                  <li class="sub-item" style:block-size={`${subRowHeight}px`}>
                    <button
                      type="button"
                      class="sub-row"
                      class:unread={rowUnread}
                      aria-current={row.key === openKey ? "true" : undefined}
                      data-message-key={row.key}
                      onclick={() => chooseMessage(thread, row)}
                    >
                      <span class="sub-top">
                        <span class="sub-from">
                          {who(row)}
                        </span>
                        {#if rowUnread}<span class="mark" role="img" aria-label={m.mail_unread()}
                          ></span>{/if}
                        <time class="when">{formatWhen(row.message.date)}</time>
                      </span>
                      <span class="sub-snippet">{row.message.snippet}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      {#if store.loadingMore}<p class="more" role="status">{m.mail_loading()}</p>
      {:else if store.hasMore && !store.searching}
        <div class="more">
          <Button variant="ghost" onclick={() => void store.loadMore()}>{m.mail_load_more()}</Button
          >
        </div>
      {/if}
    </div>
    <ContextMenu
      bind:this={menu}
      label={m.mail_actions()}
      actions={menuActions}
      entries={menuEntries}
      returnFocus={() => !menuKeepsFocus}
      onselect={menuChose}
    />
  {/if}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    min-inline-size: 0;
    border-inline-end: 1px solid var(--color-border);
  }

  .scroll {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    box-sizing: border-box;
  }

  li {
    box-sizing: border-box;
    padding: 2px 6px;
    border-block-end: 1px solid color-mix(in srgb, var(--color-border) 50%, transparent);
  }

  .head {
    position: relative;
  }

  .chosen {
    position: absolute;
    inset: 0 0 1px;
    display: flex;
    align-items: center;
    gap: 2px;
    padding-inline: 6px;
  }

  .filters[inert] {
    visibility: hidden;
  }

  .chosen-count {
    flex: 1;
    min-inline-size: 0;
    padding-inline-start: 4px;
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--text-caption);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* The tick box has its own corner at the end of the last line, free on
     every row, so it comes and goes without moving a word. */
  .tick {
    position: absolute;
    inset-block-end: 2px;
    inset-inline-end: 4px;
    display: grid;
    place-items: center;
    inline-size: 32px;
    block-size: 28px;
    padding: 0;
    border: 0;
    background: transparent;
    opacity: 0;
    cursor: pointer;
  }

  .box {
    display: grid;
    place-items: center;
    inline-size: 16px;
    block-size: 16px;
    border: 1.5px solid var(--color-muted);
    border-radius: 5px;
    box-sizing: border-box;
    color: transparent;
  }

  .tick:hover .box {
    border-color: var(--color-text);
  }

  .tick[aria-checked="true"] .box {
    border-color: var(--color-text);
    background: var(--color-text);
    color: var(--color-surface);
  }

  .tick:focus-visible {
    outline: none;
    opacity: 1;
  }

  .tick:focus-visible .box {
    outline: 2px solid var(--color-ring);
    outline-offset: 2px;
  }

  li:hover .tick,
  li[data-choosing] .tick {
    opacity: 1;
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 6px 10px;
    border-block-end: 1px solid var(--color-border);
  }

  .save-search {
    margin-inline-start: auto;
  }

  /* Takes the free space of the row and never wraps, so it moves nothing. */
  .search-progress {
    flex: 1 1 0;
    align-self: center;
    min-inline-size: 0;
    overflow: hidden;
    color: var(--color-muted);
    font-size: var(--text-caption);
    text-align: end;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .filter-chip {
    padding: 3px 9px;
    border: 1px solid transparent;
    border-radius: var(--radius-capsule);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-caption);
    font-weight: 500;
    cursor: pointer;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      color var(--motion-instant) var(--ease-smooth);
  }

  .filter-chip:hover {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .filter-chip[aria-pressed="true"] {
    border-color: var(--color-border);
    background: var(--color-fill-active);
    color: var(--color-text);
  }

  .row-head {
    position: relative;
    box-sizing: border-box;
  }

  .row {
    position: relative;
    display: grid;
    grid-template-rows: auto auto 1fr;
    gap: 2px;
    inline-size: 100%;
    block-size: 100%;
    box-sizing: border-box;
    padding: 8px 12px 8px 16px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    line-height: 1.25;
    text-align: start;
    cursor: pointer;
    min-inline-size: 0;
    overflow: hidden;
  }

  .row:hover {
    background: var(--color-fill-hover);
  }

  .row:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  li[aria-selected="true"] .row {
    background: var(--color-fill-active);
  }

  .row.pending {
    opacity: 0.6;
  }

  .rail {
    position: absolute;
    inset-block: 8px;
    inset-inline-start: 4px;
    inline-size: 3px;
    border-radius: var(--radius-capsule);
  }

  .top,
  .bottom {
    display: flex;
    align-items: center;
    gap: 6px;
    min-inline-size: 0;
  }

  .bottom {
    padding-inline-end: 22px;
  }

  .from {
    flex: 1;
    overflow: hidden;
    color: color-mix(in srgb, var(--color-text) 90%, var(--color-surface));
    font-size: var(--text-body);
    font-weight: 550;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .top.has-thread {
    padding-inline-end: 44px;
  }

  .thread-toggle {
    position: absolute;
    inset-block-start: 6px;
    inset-inline-end: 8px;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 5px;
    border: 0;
    border-radius: var(--radius-capsule);
    background: transparent;
    color: var(--color-muted);
    font: inherit;
    font-size: var(--text-caption);
    font-variant-numeric: tabular-nums;
    line-height: 1;
    cursor: pointer;
    transition:
      background-color var(--motion-instant) var(--ease-smooth),
      color var(--motion-instant) var(--ease-smooth);
  }

  .thread-toggle:hover {
    background: var(--color-fill-hover);
    color: var(--color-text);
  }

  .thread-toggle:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: 1px;
  }

  .chevron {
    display: inline-flex;
    align-items: center;
    transform: rotate(-90deg);
    transition: transform var(--motion-fast) var(--ease-smooth);
  }

  :global(:dir(rtl)) .chevron {
    transform: rotate(90deg);
  }

  .thread-toggle[aria-expanded="true"] .chevron,
  :global(:dir(rtl)) .thread-toggle[aria-expanded="true"] .chevron {
    transform: rotate(0deg);
  }

  .sub-list {
    position: relative;
    margin: 0;
    padding: 0 0 4px 22px;
    list-style: none;
    box-sizing: border-box;
  }

  .sub-list::before {
    content: "";
    position: absolute;
    inset-inline-start: 14px;
    inset-block: 4px 10px;
    inline-size: 1.5px;
    border-radius: var(--radius-capsule);
    background: var(--color-border);
    pointer-events: none;
  }

  .sub-item {
    padding: 0;
    border: 0;
    box-sizing: border-box;
  }

  .sub-row {
    display: grid;
    grid-template-rows: auto 1fr;
    gap: 2px;
    inline-size: 100%;
    block-size: 100%;
    box-sizing: border-box;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--radius-row);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    line-height: 1.25;
    text-align: start;
    cursor: pointer;
    min-inline-size: 0;
    overflow: hidden;
    animation: sub-row-in var(--motion-fast) var(--ease-out);
  }

  .sub-row:hover {
    background: var(--color-fill-hover);
  }

  .sub-row:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .sub-row[aria-current="true"] {
    background: var(--color-fill-active);
  }

  .sub-top {
    display: flex;
    align-items: center;
    gap: 6px;
    min-inline-size: 0;
  }

  .sub-from {
    flex: 1;
    overflow: hidden;
    color: color-mix(in srgb, var(--color-text) 90%, var(--color-surface));
    font-size: var(--text-label);
    font-weight: 550;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub-row.unread .sub-from {
    color: var(--color-text);
    font-weight: 700;
  }

  .sub-snippet {
    overflow: hidden;
    color: color-mix(in srgb, var(--color-text) 68%, var(--color-page));
    font-weight: 400;
    font-size: var(--text-caption);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  @keyframes sub-row-in {
    from {
      opacity: 0;
      transform: translateY(-2px);
    }

    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }

    .sub-row {
      animation: none;
    }
  }

  .mark {
    inline-size: 8px;
    block-size: 8px;
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
  }

  .when {
    color: var(--color-muted);
    font-size: var(--text-caption);
    white-space: nowrap;
  }

  .unread .when {
    color: var(--color-accent);
  }

  .subject {
    overflow: hidden;
    color: color-mix(in srgb, var(--color-text) 85%, var(--color-surface));
    font-size: var(--text-label);
    font-weight: 450;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unread .from {
    color: var(--color-text);
    font-weight: 700;
  }

  .unread .subject {
    color: var(--color-text);
    font-weight: 700;
  }

  .snippet {
    flex: 1;
    overflow: hidden;
    color: color-mix(in srgb, var(--color-text) 68%, var(--color-page));
    font-weight: 400;
    font-size: var(--text-label);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(:root[data-contrast="true"]) .from,
  :global(:root[data-contrast="true"]) .subject,
  :global(:root[data-contrast="true"]) .snippet,
  :global(:root[data-contrast="true"]) .sub-from,
  :global(:root[data-contrast="true"]) .sub-snippet,
  :global(:root[data-contrast="true"]) .when {
    color: var(--color-text);
  }

  .icon {
    display: inline-flex;
    color: var(--color-muted);
  }

  .flag {
    color: var(--color-warning);
  }

  .state,
  .banner,
  .more {
    margin: 0;
    padding: 16px;
    color: var(--color-muted);
    font-size: var(--text-body);
    text-align: center;
  }

  .state {
    display: grid;
    justify-items: center;
    gap: 12px;
  }

  .banner {
    padding: 6px 12px;
    border-block-end: 1px solid var(--color-border);
    background: var(--color-fill);
    font-size: var(--text-label);
  }
</style>
