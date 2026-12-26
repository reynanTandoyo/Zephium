<!--
  The folders of every account: "All inboxes" first, then each account with
  its special-use folders before the rest, and unread counts. A folder also
  accepts dropped messages. Each account header folds its folders away; the
  fold is remembered per account (folderFold). Saved searches (T-701) sit
  under "All inboxes" as virtual folders; their menu removes one.
-->
<script lang="ts">
  import Alert02Icon from "@hugeicons/core-free-icons/Alert02Icon";
  import Archive02Icon from "@hugeicons/core-free-icons/Archive02Icon";
  import ArrowDown01Icon from "@hugeicons/core-free-icons/ArrowDown01Icon";
  import Delete02Icon from "@hugeicons/core-free-icons/Delete02Icon";
  import Folder01Icon from "@hugeicons/core-free-icons/Folder01Icon";
  import InboxIcon from "@hugeicons/core-free-icons/InboxIcon";
  import SentIcon from "@hugeicons/core-free-icons/SentIcon";
  import SpamIcon from "@hugeicons/core-free-icons/SpamIcon";
  import PencilEdit02Icon from "@hugeicons/core-free-icons/PencilEdit02Icon";
  import PaintBrush01Icon from "@hugeicons/core-free-icons/PaintBrush01Icon";
  import Mail01Icon from "@hugeicons/core-free-icons/Mail01Icon";
  import Search01Icon from "@hugeicons/core-free-icons/Search01Icon";
  import Clock01Icon from "@hugeicons/core-free-icons/Clock01Icon";
  import type { IconSvgElement } from "@hugeicons/svelte";
  import { tick } from "svelte";
  import type { MailAccountV1, MailFolderRoleV1, MailFolderV1 } from "$shared/ipc/bindings";
  import * as m from "$shared/i18n/messages";
  import { ALL_INBOXES, folderFold, type MailStore } from "$domain/mail";
  import { colours } from "$domain/colours";
  import { SwatchGrid } from "$shared/ui/SwatchPicker";
  import Icon from "$shared/ui/Icon";
  import { tooltip } from "$shared/ui/Tooltip";
  import {
    ContextMenu,
    contextMenuTrigger,
    type MenuAction,
    type MenuEntry,
  } from "$shared/ui/Menu";
  import { SignInRow, type RetryResult } from "$features/accounts";
  import { splitFolders } from "../lib/folder-groups";
  import { accountMenu, folderMenu } from "../lib/menus";
  import { folderLabel, reasonText } from "../lib/text";

  let {
    store,
    ondropmessages,
    onselect,
    onmenu,
    onaccountmenu,
    onpassword,
  }: {
    store: MailStore;
    /**
     * "Sign in again" on a password account whose sign-in failed: open the
     * place where its password is typed (T-779).
     */
    onpassword?: (account: MailAccountV1) => void;
    /** Message keys dropped on a folder of an account. */
    ondropmessages: (keys: string[], account: string, folder: string) => void;
    onselect?: () => void;
    /**
     * A folder menu entry was chosen. `anchor` is the folder's row, where a
     * prompt for a name or a yes opens.
     */
    onmenu?: (id: string, account: string, folder: MailFolderV1, anchor: HTMLElement) => void;
    /** An account menu entry was chosen; `anchor` is the account's header. */
    onaccountmenu?: (id: string, account: MailAccountV1, anchor: HTMLElement) => void;
  } = $props();

  const icons: Record<MailFolderRoleV1, IconSvgElement> = {
    inbox: InboxIcon,
    drafts: PencilEdit02Icon,
    sent: SentIcon,
    archive: Archive02Icon,
    junk: SpamIcon,
    trash: Delete02Icon,
    other: Folder01Icon,
  };

  let dropTarget = $state<string | null>(null);
  let accountDropTarget = $state<string | null>(null);
  let accountDrag = $state<{
    id: string;
    startY: number;
    active: boolean;
    overId: string | null;
  } | null>(null);
  let suppressNextAccountClick = false;
  let treeEl = $state<HTMLElement | undefined>();
  let editingAccount = $state<{ id: string; mode: "rename" | "colour"; name: string } | null>(null);
  const uid = $props.id();

  function reorderAccounts(draggedId: string, targetId: string) {
    const toIdx = store.accounts.findIndex((a) => a.id === targetId);
    if (toIdx === -1 || draggedId === targetId) return;
    void store.placeAccount(draggedId, toIdx);
  }

  function findAccountAtY(clientY: number): string | null {
    if (!treeEl) return null;
    const sections = [...treeEl.querySelectorAll<HTMLElement>("section.account[data-account-id]")];
    if (sections.length === 0) return null;
    for (const sec of sections) {
      const r = sec.getBoundingClientRect();
      if (clientY >= r.top && clientY <= r.bottom) {
        return sec.dataset.accountId ?? null;
      }
    }
    const first = sections[0]!.getBoundingClientRect();
    if (clientY < first.top) return sections[0]!.dataset.accountId ?? null;
    return sections[sections.length - 1]!.dataset.accountId ?? null;
  }

  let stopAccountDrag: (() => void) | null = null;
  $effect(() => () => stopAccountDrag?.());

  function startAccountPointerDrag(event: PointerEvent, accountId: string) {
    // A new press starts clean: a drag that ended over another header left no click to eat.
    suppressNextAccountClick = false;
    if (event.button !== 0 || store.accounts.length < 2) return;
    stopAccountDrag?.();
    const startY = event.clientY;
    accountDrag = { id: accountId, startY, active: false, overId: null };

    const onMove = (moveEvent: PointerEvent) => {
      if (!accountDrag) return;
      if (!accountDrag.active) {
        if (Math.abs(moveEvent.clientY - accountDrag.startY) < 5) return;
        accountDrag.active = true;
        suppressNextAccountClick = true;
      }
      const overId = findAccountAtY(moveEvent.clientY);
      accountDrag.overId = overId;
      accountDropTarget = overId && overId !== accountDrag.id ? overId : null;
    };

    const finish = (commit: boolean) => {
      cleanup();
      const current = accountDrag;
      accountDrag = null;
      accountDropTarget = null;
      if (commit && current?.active && current.overId && current.overId !== current.id) {
        reorderAccounts(current.id, current.overId);
      }
      // The click that follows a drag on the same header is eaten; any other is not.
      if (current?.active) setTimeout(() => (suppressNextAccountClick = false), 0);
    };

    const onUp = () => finish(true);
    const onCancel = () => finish(false);
    const onKey = (keyEvent: KeyboardEvent) => {
      if (keyEvent.key !== "Escape" || !accountDrag?.active) return;
      keyEvent.preventDefault();
      keyEvent.stopPropagation();
      finish(false);
    };

    const cleanup = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey, true);
      stopAccountDrag = null;
    };

    stopAccountDrag = cleanup;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey, true);
  }

  async function saveAccountEdit(
    account: MailAccountV1,
    patch: { display_name?: string; colour?: string },
  ) {
    const nextName = patch.display_name?.trim();
    await store.updateAccount({
      id: account.id,
      display_name: nextName && nextName.length > 0 ? nextName : account.display_name,
      email: account.email,
      imap: account.imap,
      smtp: account.smtp,
      username: account.username,
      colour: patch.colour ?? account.colour,
      signature: account.signature,
      save_sent_copy: account.save_sent_copy,
      password: null,
      aliases: account.aliases ?? [],
    });
    editingAccount = null;
  }

  /** The warning mark on an account's row: unfold it and land on "Sign in again". */
  async function openSignIn(account: string) {
    if (folderFold.isCollapsed(account)) folderFold.toggleAccount(account);
    await tick();
    const button = treeEl?.querySelector<HTMLElement>(
      `section[data-account-id="${CSS.escape(account)}"] .failed-sign-in button`,
    );
    button?.scrollIntoView({ block: "nearest" });
    button?.focus();
  }

  /** "Try again" beside a failed sign-in: the server is asked once more, nothing changes. */
  async function retrySignIn(account: string): Promise<RetryResult> {
    const outcome = await store.retrySignIn(account);
    return outcome.ok ? { ok: true } : { ok: false, reason: reasonText(outcome.error) };
  }

  const selected = (account: string, path: string) =>
    !store.savedSearch &&
    !store.showScheduled &&
    store.selection.account === account &&
    store.selection.folder === path;

  function acceptsDrop(event: DragEvent) {
    return event.dataTransfer?.types.includes("application/x-zephium-mail") ?? false;
  }

  function drop(event: DragEvent, account: string, folder: MailFolderV1) {
    dropTarget = null;
    const raw = event.dataTransfer?.getData("application/x-zephium-mail");
    if (!raw) return;
    event.preventDefault();
    try {
      const keys: unknown = JSON.parse(raw);
      if (Array.isArray(keys) && keys.every((key) => typeof key === "string")) {
        ondropmessages(keys as string[], account, folder.path);
      }
    } catch {
      // Not ours: ignore a foreign drag.
    }
  }

  const totalUnread = $derived(store.unread);

  // A folder the pointer rests on for 250 ms is read in the background, so opening
  // it shows its list at once (T-398). A quick pass reads nothing: leaving the
  // folder or clicking it cancels the timer, and the tree's teardown clears it.
  const REST_MS = 250;
  let restTimer: ReturnType<typeof setTimeout> | undefined;
  function rest(account: string, folder: string) {
    clearTimeout(restTimer);
    restTimer = setTimeout(() => {
      restTimer = undefined;
      void store.prefetch(account, folder);
    }, REST_MS);
  }
  function unrest() {
    clearTimeout(restTimer);
    restTimer = undefined;
  }
  $effect(() => unrest);

  // The folder menu (T-365): right-click, the Menu key or Shift+F10 on a folder.
  let menu = $state<ReturnType<typeof ContextMenu> | undefined>();
  let menuActions = $state.raw<MenuAction[]>([]);
  let menuEntries = $state.raw<MenuEntry[]>([]);
  let menuLabel = $state("");
  let menuTarget: { account: string; folder: MailFolderV1; anchor: HTMLElement } | null = null;
  // Entries that open a prompt move focus to it: the menu must not hand it back to the row.
  let menuKeepsFocus = false;
  const opensPrompt = (id: string) =>
    ["folder.new", "folder.new_sub", "folder.rename", "folder.delete", "folder.empty"].includes(id);

  /** The folder menu; Move to is a submenu of the account's user folders and the top level. */
  function menuFor(
    account: string,
    folder: MailFolderV1,
  ): {
    actions: MenuAction[];
    entries: MenuEntry[];
  } {
    const delimiter = folder.delimiter || "/";
    // A folder cannot move under itself or under one of its own subfolders.
    const inside = (path: string) =>
      path === folder.path || path.startsWith(folder.path + delimiter);
    const targets: MenuEntry[] = [
      { kind: "item", id: "folder.move:", label: m.mail_folder_top_level(), icon: Folder01Icon },
      ...store
        .foldersOf(account)
        .filter((candidate) => candidate.role === "other" && !inside(candidate.path))
        .map((candidate): MenuEntry => ({
          kind: "item",
          id: `folder.move:${candidate.path}`,
          label: folderLabel(candidate),
          icon: Folder01Icon,
        })),
    ];
    const built = folderMenu({
      role: folder.role,
      protected: store.isProtected(folder),
      unread: folder.unread,
    });
    return {
      actions: built.actions,
      entries: built.entries.map((entry): MenuEntry => {
        if (entry.kind === "item" && entry.id === "folder.move") {
          return { kind: "submenu", label: entry.label, icon: entry.icon, entries: targets };
        }
        return entry;
      }),
    };
  }

  function openFolderMenu(
    event: MouseEvent | KeyboardEvent,
    account: string,
    folder: MailFolderV1,
  ) {
    const anchor = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
    if (!anchor) return;
    menuTarget = { account, folder, anchor };
    menuLabel = folderLabel(folder);
    const built = menuFor(account, folder);
    menuActions = built.actions;
    menuEntries = built.entries;
    menuKeepsFocus = false;
    menu?.open(event);
  }

  function menuChose(id: string) {
    if (!menuTarget) return;
    menuKeepsFocus = opensPrompt(id);
    onmenu?.(id, menuTarget.account, menuTarget.folder, menuTarget.anchor);
  }

  // The saved-search menu (T-701): right-click, the Menu key or Shift+F10.
  let searchMenu = $state<ReturnType<typeof ContextMenu> | undefined>();
  let searchMenuLabel = $state("");
  let searchTarget: string | null = null;
  const searchEntries: MenuEntry[] = [
    { kind: "item", id: "search.remove", label: m.mail_saved_search_remove(), icon: Delete02Icon },
  ];

  function openSearchMenu(event: MouseEvent | KeyboardEvent, id: string, name: string) {
    searchTarget = id;
    searchMenuLabel = name;
    searchMenu?.open(event);
  }

  function searchChose(id: string) {
    if (id === "search.remove" && searchTarget) void store.removeSavedSearch(searchTarget);
  }

  // The account menu (T-366): right-click, the Menu key or Shift+F10 on an account header.
  let accountMenuRef = $state<ReturnType<typeof ContextMenu> | undefined>();
  let accountActions = $state.raw<MenuAction[]>([]);
  let accountEntries = $state.raw<MenuEntry[]>([]);
  let accountLabel = $state("");
  let accountTarget: { account: MailAccountV1; anchor: HTMLElement } | null = null;
  // Settings and remove open a page or a prompt: the menu must not take focus back.
  let accountKeepsFocus = false;

  function openAccountMenu(event: MouseEvent | KeyboardEvent, account: MailAccountV1) {
    const anchor = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
    if (!anchor) return;
    accountTarget = { account, anchor };
    accountLabel = account.display_name;
    const built = accountMenu({
      name: account.display_name,
      collapsed: folderFold.isCollapsed(account.id),
    });
    accountActions = built.actions;
    accountEntries = [
      {
        kind: "item",
        id: "account.rename",
        label: m.mail_account_rename(),
        icon: PencilEdit02Icon,
      },
      {
        kind: "item",
        id: "account.colour",
        label: m.mail_account_colour(),
        icon: PaintBrush01Icon,
      },
      { kind: "separator" },
      ...built.entries,
    ];
    accountKeepsFocus = false;
    accountMenuRef?.open(event);
  }

  function accountChose(id: string) {
    if (!accountTarget) return;
    if (id === "account.rename") {
      accountKeepsFocus = true;
      editingAccount = {
        id: accountTarget.account.id,
        mode: "rename",
        name: accountTarget.account.display_name,
      };
      return;
    }
    if (id === "account.colour") {
      accountKeepsFocus = true;
      editingAccount = {
        id: accountTarget.account.id,
        mode: "colour",
        name: accountTarget.account.display_name,
      };
      return;
    }
    accountKeepsFocus = id === "account.settings" || id === "account.remove";
    onaccountmenu?.(id, accountTarget.account, accountTarget.anchor);
  }
</script>

<nav class="tree" aria-label={m.mail_folders()} bind:this={treeEl}>
  <button
    type="button"
    class="folder"
    aria-current={selected(ALL_INBOXES, "INBOX") ? "page" : undefined}
    onclick={() => {
      void store.select(ALL_INBOXES, "INBOX");
      onselect?.();
    }}
  >
    <Icon icon={Mail01Icon} size={16} />
    <span class="name">{m.mail_all_inboxes()}</span>
    {#if totalUnread > 0}<span
        class="count"
        aria-label={m.mail_folder_unread({ count: totalUnread })}>{totalUnread}</span
      >{/if}
  </button>

  {#if store.savedSearches.length > 0}
    <section class="saved" aria-label={m.mail_saved_searches()}>
      {#each store.savedSearches as search (search.id)}
        <button
          type="button"
          class="folder"
          aria-current={store.savedSearch === search.id ? "page" : undefined}
          title={search.query || undefined}
          use:contextMenuTrigger={(event) => openSearchMenu(event, search.id, search.name)}
          onclick={() => {
            void store.openSavedSearch(search.id);
            onselect?.();
          }}
        >
          <Icon icon={Search01Icon} size={16} />
          <span class="name">{search.name}</span>
        </button>
      {/each}
    </section>
  {/if}

  {#if store.scheduled.length > 0}
    <button
      type="button"
      class="folder"
      aria-current={store.showScheduled ? "page" : undefined}
      onclick={() => {
        store.openScheduled();
        onselect?.();
      }}
    >
      <Icon icon={Clock01Icon} size={16} />
      <span class="name">{m.mail_scheduled()}</span>
      <span class="count" aria-label={m.mail_scheduled_count({ count: store.scheduled.length })}
        >{store.scheduled.length}</span
      >
    </button>
  {/if}

  {#each store.accounts as account, index (account.id)}
    {@const collapsed = folderFold.isCollapsed(account.id)}
    {@const listId = `${uid}-folders-${index}`}
    {@const labelsId = `${uid}-labels-${index}`}
    {@const groups = splitFolders(store.foldersOf(account.id))}
    {@const labelSelected =
      store.selection.account === account.id &&
      groups.labels.some((folder) => folder.path === store.selection.folder)}
    <section class="account" data-account-id={account.id} aria-label={account.display_name}>
      <h3>
        <button
          type="button"
          class="account-toggle"
          class:account-dragging={accountDrag?.active && accountDrag.id === account.id}
          class:account-drop={accountDropTarget === account.id}
          data-tauri-drag-region="false"
          aria-expanded={!collapsed}
          aria-controls={listId}
          aria-label={collapsed
            ? m.mail_account_expand({ name: account.display_name })
            : m.mail_account_collapse({ name: account.display_name })}
          onpointerdown={(event) => startAccountPointerDrag(event, account.id)}
          onclick={() => {
            if (suppressNextAccountClick) {
              suppressNextAccountClick = false;
              return;
            }
            folderFold.toggleAccount(account.id);
          }}
          use:contextMenuTrigger={(event) => openAccountMenu(event, account)}
        >
          <span class="chevron" aria-hidden="true"><Icon icon={ArrowDown01Icon} size={12} /></span>
          <span class="dot" style:background={account.colour} aria-hidden="true"></span>
          <span class="who">{account.display_name}</span>
        </button>
        {#if account.sign_in_failed && collapsed}
          <!-- Unfolded, the row below says it (T-1251). -->
          {@const warning = `${account.display_name || account.email}: ${m.accounts_sign_in_failed()}`}
          <button
            type="button"
            class="sign-in-mark"
            data-tauri-drag-region="false"
            aria-label={warning}
            use:tooltip={{ label: m.accounts_sign_in_failed() }}
            onclick={() => void openSignIn(account.id)}
          >
            <Icon icon={Alert02Icon} size={14} />
          </button>
        {/if}
      </h3>
      {#if editingAccount?.id === account.id}
        {#if editingAccount.mode === "rename"}
          <form
            class="account-edit"
            onsubmit={(event) => {
              event.preventDefault();
              if (editingAccount)
                void saveAccountEdit(account, { display_name: editingAccount.name });
            }}
          >
            <input
              type="text"
              class="account-name-input"
              aria-label={m.mail_account_rename()}
              bind:value={editingAccount.name}
              onkeydown={(event) => {
                if (event.key === "Escape") editingAccount = null;
              }}
            />
          </form>
        {:else}
          <!-- Escape closes the colour choice, as it does the rename field. -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="account-swatches"
            onkeydown={(event) => {
              if (event.key === "Escape") editingAccount = null;
            }}
          >
            <SwatchGrid
              label={m.mail_account_colour()}
              columns={6}
              colours={colours.all()}
              value={account.colour}
              onpick={(hex) => void saveAccountEdit(account, { colour: hex })}
              onadd={(hex, name) => colours.addCustom(hex, name)}
            />
          </div>
        {/if}
      {/if}
      <div
        class="folders"
        id={listId}
        hidden={collapsed}
        data-signed-out={account.sign_in_failed || undefined}
      >
        <!-- "Sign in again" stands under the account's name (T-779, DEC-081)
             as one row like the folders below it (T-1251). -->
        <SignInRow
          class="failed-sign-in"
          failed={account.sign_in_failed === true}
          mail={account}
          name={account.display_name || account.email}
          message={m.accounts_sign_in_failed()}
          onretry={() => retrySignIn(account.id)}
          onpassword={onpassword ? () => onpassword(account) : undefined}
          onsignedin={(outcome) => {
            if (outcome.mail) store.accountRenewed(outcome.mail);
          }}
        />
        {#if store.folderFailures.includes(account.id)}
          <p class="failed" role="status">{m.mail_folders_failed()}</p>
        {/if}
        {#each groups.system as folder (folder.path)}
          {@render folderRow(account.id, folder)}
        {/each}
        {#if groups.labels.length > 0}
          {@const labelsShown = labelSelected || folderFold.isLabelsOpen(account.id)}
          {@const hiddenUnread = groups.labels.reduce((sum, folder) => sum + folder.unread, 0)}
          <!-- A selected label is never hidden: the group stays open while it is. -->
          <button
            type="button"
            class="folder labels-toggle"
            aria-expanded={labelsShown}
            aria-controls={labelsId}
            aria-disabled={labelSelected ? "true" : undefined}
            onclick={() => {
              if (!labelSelected) folderFold.toggleLabels(account.id);
            }}
          >
            <span class="chevron" aria-hidden="true"><Icon icon={ArrowDown01Icon} size={16} /></span
            >
            <span class="name">{m.mail_labels_group()}</span>
            {#if !labelsShown && hiddenUnread > 0}<span
                class="count"
                aria-label={m.mail_folder_unread({ count: hiddenUnread })}>{hiddenUnread}</span
              >{/if}
          </button>
          <div class="folders" id={labelsId} hidden={!labelsShown}>
            {#each groups.labels as folder (folder.path)}
              {@render folderRow(account.id, folder)}
            {/each}
          </div>
        {/if}
      </div>
    </section>
  {/each}
</nav>

{#snippet folderRow(account: string, folder: MailFolderV1)}
  <button
    type="button"
    class="folder"
    class:drop={dropTarget === `${account}/${folder.path}`}
    aria-current={selected(account, folder.path) ? "page" : undefined}
    onpointerenter={() => rest(account, folder.path)}
    onpointerleave={unrest}
    onclick={() => {
      unrest();
      void store.select(account, folder.path);
      onselect?.();
    }}
    ondragover={(event) => {
      if (!acceptsDrop(event)) return;
      event.preventDefault();
      dropTarget = `${account}/${folder.path}`;
    }}
    ondragleave={() => (dropTarget = null)}
    ondrop={(event) => drop(event, account, folder)}
    use:contextMenuTrigger={(event) => openFolderMenu(event, account, folder)}
  >
    <Icon icon={icons[folder.role]} size={16} />
    <span class="name">{folderLabel(folder)}</span>
    {#if folder.unread > 0}<span
        class="count"
        aria-label={m.mail_folder_unread({ count: folder.unread })}>{folder.unread}</span
      >{/if}
  </button>
{/snippet}

<ContextMenu
  bind:this={menu}
  label={menuLabel}
  actions={menuActions}
  entries={menuEntries}
  returnFocus={() => !menuKeepsFocus}
  onselect={menuChose}
/>
<ContextMenu
  bind:this={searchMenu}
  label={searchMenuLabel}
  entries={searchEntries}
  onselect={searchChose}
/>
<ContextMenu
  bind:this={accountMenuRef}
  label={accountLabel}
  actions={accountActions}
  entries={accountEntries}
  returnFocus={() => !accountKeepsFocus}
  onselect={accountChose}
/>

<style>
  .tree {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 8px;
    overflow-y: auto;
    min-inline-size: 0;
  }

  .account {
    display: grid;
    gap: 2px;
    margin-block-start: 12px;
  }

  .saved {
    display: grid;
    gap: 2px;
    margin-block-start: 2px;
  }

  .folders {
    display: grid;
    gap: 2px;
    min-inline-size: 0;
  }

  .folders[hidden] {
    display: none;
  }

  h3 {
    display: flex;
    align-items: center;
    margin: 0;
    color: var(--color-muted);
    font-size: var(--text-caption);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    min-inline-size: 0;
  }

  /* The header row keeps one height folded or not: only the chevron turns. */
  .account-toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    inline-size: 100%;
    min-inline-size: 0;
    padding: 4px 10px;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: inherit;
    font: inherit;
    letter-spacing: inherit;
    text-align: start;
    text-transform: inherit;
    user-select: none;
    touch-action: none;
    cursor: grab;
  }

  /* No taller than the header text, so the row keeps its height (DEC-022). */
  .sign-in-mark {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    inline-size: 24px;
    block-size: 20px;
    margin-inline-end: 4px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-danger);
    cursor: pointer;
  }

  .sign-in-mark:hover {
    background: var(--color-fill-hover);
  }

  .sign-in-mark:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .account-toggle.account-dragging {
    opacity: 0.6;
    cursor: grabbing;
  }

  .account-toggle.account-drop {
    outline: 1.5px solid var(--color-accent);
    background: var(--color-accent-soft);
    border-radius: var(--radius-row);
  }

  .account-edit {
    padding: 2px 6px 4px;
  }

  .account-name-input {
    box-sizing: border-box;
    inline-size: 100%;
    padding: 4px 8px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-field);
    background: var(--color-field);
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-label);
  }

  .account-swatches {
    min-inline-size: 0;
    padding: 4px 8px 6px;
  }

  .account-toggle:hover {
    background: var(--color-fill-hover);
    color: var(--color-muted);
  }

  .account-toggle:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .chevron {
    display: inline-flex;
    flex: none;
    transition: transform var(--motion-fast) var(--ease-out);
  }

  [aria-expanded="false"] > .chevron {
    transform: rotate(-90deg);
  }

  [aria-expanded="false"]:dir(rtl) > .chevron {
    transform: rotate(90deg);
  }

  .labels-toggle {
    color: var(--color-muted);
  }

  .labels-toggle[aria-disabled="true"] {
    cursor: default;
  }

  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }

  .who {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    flex: none;
    inline-size: 8px;
    block-size: 8px;
    border-radius: var(--radius-capsule);
  }

  .failed {
    margin: 0;
    padding: 2px 10px;
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  /* The folder rows' inset, so the status line and the buttons share the
     start edge of the folder icons and the account's chevron above. */
  .folders :global(.failed-sign-in) {
    margin-block: 2px;
  }

  .folder {
    display: flex;
    align-items: center;
    gap: 8px;
    min-inline-size: 0;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--text-body);
    text-align: start;
    cursor: pointer;
  }

  .folder:hover {
    background: var(--color-fill-hover);
  }

  .folder[aria-current="page"] {
    background: var(--color-fill-active);
    font-weight: 550;
  }

  .folder.drop {
    background: var(--color-accent-soft);
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .folder:focus-visible {
    outline: 2px solid var(--color-ring);
    outline-offset: -2px;
  }

  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    color: var(--color-muted);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
  }

  /* No new mail comes in until the account is signed in; what is here can
     still be read. */
  .folders[data-signed-out] .folder {
    opacity: 0.6;
  }
</style>
