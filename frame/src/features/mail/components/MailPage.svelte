<!--
  Mail as a full-window mode: folders, the message list, and the reading
  pane or the message being written. With no account it opens the account
  setup. Rust owns accounts and servers; this page shows what the store
  last read and what each action's answer said.
-->
<script lang="ts" module>
  import {
    activeFilters,
    ALL_INBOXES,
    holdMailStore,
    keptMailStore,
    composeRequest,
    folderFold,
    mailSidebar,
    mailtoInbox,
    MailStore,
    MAX_SEARCH_NAME,
    formatAddresses,
    passwordRequest,
    releaseMailStore,
    type MailFailure,
    type MailRow,
    type MailThread,
  } from "$domain/mail";

  /** New-mail toast clicks each kept store has already answered. */
  const handledInboxRequests = new WeakMap<MailStore, number>();
</script>

<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { commands, type MailAccountV1, type MailFolderV1 } from "$shared/ipc/bindings";
  import Archive02Icon from "@hugeicons/core-free-icons/Archive02Icon";
  import AlarmClockIcon from "@hugeicons/core-free-icons/AlarmClockIcon";
  import ArrowLeft01Icon from "@hugeicons/core-free-icons/ArrowLeft01Icon";
  import Delete02Icon from "@hugeicons/core-free-icons/Delete02Icon";
  import Flag01Icon from "@hugeicons/core-free-icons/Flag01Icon";
  import Forward01Icon from "@hugeicons/core-free-icons/Forward01Icon";
  import FolderTransferIcon from "@hugeicons/core-free-icons/FolderTransferIcon";
  import FilterMailCircleIcon from "@hugeicons/core-free-icons/FilterMailCircleIcon";
  import FilterHorizontalIcon from "@hugeicons/core-free-icons/FilterHorizontalIcon";
  import InboxIcon from "@hugeicons/core-free-icons/InboxIcon";
  import Mail01Icon from "@hugeicons/core-free-icons/Mail01Icon";
  import SentIcon from "@hugeicons/core-free-icons/SentIcon";
  import SidebarLeftIcon from "@hugeicons/core-free-icons/SidebarLeftIcon";
  import MailOpen01Icon from "@hugeicons/core-free-icons/MailOpen01Icon";
  import MailReply01Icon from "@hugeicons/core-free-icons/MailReply01Icon";
  import MailReplyAll01Icon from "@hugeicons/core-free-icons/MailReplyAll01Icon";
  import MailRemove01Icon from "@hugeicons/core-free-icons/MailRemove01Icon";
  import PencilEdit02Icon from "@hugeicons/core-free-icons/PencilEdit02Icon";
  import Refresh01Icon from "@hugeicons/core-free-icons/Refresh01Icon";
  import UserAdd01Icon from "@hugeicons/core-free-icons/UserAdd01Icon";
  import SpamIcon from "@hugeicons/core-free-icons/SpamIcon";
  import SparklesIcon from "@hugeicons/core-free-icons/SparklesIcon";
  import * as m from "$shared/i18n/messages";
  import type { AddedAccounts } from "$domain/account-setup";
  import { AiApps, askRequest, type AskRequest } from "$domain/ai";
  import { preferences } from "$domain/preferences";
  import { tabs } from "$domain/tabs";
  import { formatDateTime } from "$domain/time";
  import * as tools from "$session/tools.svelte";
  import Button from "$shared/ui/Button";
  import Icon from "$shared/ui/Icon";
  import IconButton from "$shared/ui/IconButton";
  import Menu from "$shared/ui/Menu";
  import type { MenuEntry } from "$shared/ui/Menu";
  import SearchField from "$shared/ui/SearchField";
  import { tooltip } from "$shared/ui/Tooltip";
  import { AddAccountForm } from "$features/accounts";
  import ComposePane from "./ComposePane.svelte";
  import { laterChoices, localInputValue } from "../lib/send-later";
  import FolderTree from "./FolderTree.svelte";
  // The small name/confirm card loads on first use (bundle budget); it floats
  // over the row or button it answers, so nothing moves while it loads.
  const loadFolderPrompt = () => import("./FolderPrompt.svelte");
  import MessageList from "./MessageList.svelte";
  import ReadingPane from "./ReadingPane.svelte";
  import { KEYS, shortcutFor, type MailShortcut } from "../lib/shortcuts";
  import { mailAskRefs } from "../lib/ask-refs";
  import { folderLabel, reasonText, tip } from "../lib/text";

  let {
    // Account settings from the account menu (T-366); the page itself has no accounts list (T-335).
    onopenaccounts,
    // Settings > Mail, where an account's password is typed (T-779).
    onopenmailsettings,
    profile,
  }: { onopenaccounts?: () => void; onopenmailsettings?: () => void; profile?: string } = $props();

  /** "Sign in again" on a password account: its editor opens with the password field. */
  function askPassword(account: MailAccountV1) {
    passwordRequest.ask(account.id);
    (onopenmailsettings ?? onopenaccounts)?.();
  }

  // The shell keys this page by profile, so the id is read once. A profile's
  // store outlives the page (T-343): leaving Mail and coming back shows the
  // same folder, message, search, scroll and draft, refreshed quietly. With no
  // profile there is nothing to key a kept store by, so the page owns its own.
  // Mail's settings live in Settings > Mail, reached from the profile menu
  // (T-335, T-526); this page shows the mail itself or the account setup.
  const activeProfile = $derived(profile ?? tabs.profile()?.id ?? null);
  const profileId = untrack(() => profile ?? tabs.profile()?.id ?? null);
  const store = profileId === null ? new MailStore() : keptMailStore(profileId);
  let searchField = $state<HTMLInputElement | undefined>();
  let list = $state<ReturnType<typeof MessageList> | undefined>();
  let reading = $state<ReturnType<typeof ReadingPane> | undefined>();
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  // The search filter (T-746): a button inside the right end of the search
  // bar and the panel it opens under the bar.
  let filterOpen = $state(false);
  let filterButton = $state<HTMLButtonElement | undefined>();
  let searchBox = $state<HTMLElement | undefined>();
  const filterCount = $derived(activeFilters(store.searchFilter));

  function closeFilter() {
    filterOpen = false;
    filterButton?.focus();
  }

  // A press outside the search bar and its panel closes the panel.
  $effect(() => {
    if (!filterOpen) return;
    const outside = (event: PointerEvent) => {
      if (searchBox && !searchBox.contains(event.target as Node)) filterOpen = false;
    };
    document.addEventListener("pointerdown", outside, true);
    return () => document.removeEventListener("pointerdown", outside, true);
  });
  // The message menu's source view and short notices (T-363).
  type SourceView =
    | { state: "loading" }
    | { state: "ready"; text: string; truncated: boolean }
    | { state: "failed"; error: MailFailure };
  let sourceView = $state<SourceView | null>(null);
  let sourceSeq = 0;
  let sourceOpener: HTMLElement | null = null;
  let sourceClose = $state<HTMLButtonElement | undefined>();
  let snoozeTrigger = $state<HTMLElement | undefined>();

  // In a small window the folder column folds by itself, so the message keeps
  // the room; the person can still open it (T-1204). The kept choice is not
  // changed by the window's size.
  let pageWidth = $state(untrack(() => window.innerWidth));
  let openedNarrow = $state(false);
  const narrow = $derived(pageWidth > 900 && pageWidth < 1080);
  const sideCompact = $derived(mailSidebar.compact || (narrow && !openedNarrow));
  function toggleSide() {
    if (!narrow) return mailSidebar.toggle();
    if (sideCompact && mailSidebar.compact) mailSidebar.toggle();
    openedNarrow = !openedNarrow;
  }
  // The slim rail (T-716) offers the open account's role folders, or the first account's.
  const railAccount = $derived(
    store.selection.account === ALL_INBOXES ? store.accounts[0]?.id : store.selection.account,
  );
  const railIcons = {
    inbox: InboxIcon,
    drafts: PencilEdit02Icon,
    sent: SentIcon,
    archive: Archive02Icon,
    junk: SpamIcon,
    trash: Delete02Icon,
  } as const;
  const railFolders = $derived(
    railAccount
      ? store
          .foldersOf(railAccount)
          .filter((folder) => folder.role !== "other")
          .map((folder) => ({ folder, icon: railIcons[folder.role as keyof typeof railIcons] }))
          .filter((entry) => entry.icon)
      : [],
  );
  // Filter rules over the reading pane (T-702): the account to start with, or null when closed.
  let rulesFor = $state<string | null>(null);
  let rulesClose = $state<HTMLButtonElement | undefined>();
  let rulesOpener: HTMLElement | null = null;
  let flash = $state<string | null>(null);
  let flashTimer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    if (profileId !== null) holdMailStore(profileId);
    void store.start();
    return () => {
      clearTimeout(searchTimer);
      clearTimeout(flashTimer);
      if (sentOpenKey !== null) {
        sentOpenKey = null;
        sendOpenEmail(null);
      }
      if (profileId === null) store.dispose();
      else releaseMailStore(profileId);
    };
  });

  // Tell the desktop which email is open in the reading pane (T-1594).
  // Only the three ids leave Mail; a failed call is ignored and changes nothing here.
  function sendOpenEmail(ref: { account: string; folder: string; uid: number } | null) {
    try {
      void Promise.resolve(commands.mailOpenSet(ref)).catch(() => {});
    } catch {
      // Best effort: a refusal or failure changes nothing in Mail.
    }
  }

  const openRow = $derived(store.open?.row ?? null);
  const openKey = $derived(openRow?.key ?? null);
  let sentOpenKey: string | null = null;
  $effect(() => {
    const key = openKey;
    const target = untrack(() => openRow);
    if (key === sentOpenKey) return;
    sentOpenKey = key;
    sendOpenEmail(
      target ? { account: target.account, folder: target.folder, uid: target.message.uid } : null,
    );
  });

  // A clicked mailto: link waits in the inbox until the accounts are read; then
  // it becomes a prefilled message, whatever Mail was showing.
  $effect(() => {
    if (!mailtoInbox.pending || store.accountsState !== "ready" || !store.accounts.length) return;
    const link = mailtoInbox.take();
    if (link && store.startComposeFromLink(link)) store.view = "mail";
  });

  // A clicked new-mail toast: back from the account setup to the inboxes. The
  // store is kept across visits, so a click is handled once, also one that
  // came while Mail was hidden.
  $effect(() => {
    const requests = store.inboxRequests;
    if (requests <= (handledInboxRequests.get(store) ?? 0)) return;
    handledInboxRequests.set(store, requests);
    store.view = "mail";
  });

  // A question takes focus on its safe answer, never on the destructive one.
  let keepLink = $state<HTMLButtonElement | undefined>();
  let keepMessages = $state<HTMLButtonElement | undefined>();
  $effect(() => {
    if (store.pendingLink && store.compose) keepLink?.focus();
  });
  $effect(() => {
    if (store.permanentDelete) keepMessages?.focus();
  });

  // The message that held a waiting link was closed or sent: open the link now.
  $effect(() => {
    if (store.pendingLink && !store.compose) void store.acceptPendingLink(false);
  });

  const ready = $derived(store.open?.state === "ready" ? store.open : null);
  const row = $derived(ready?.row ?? null);
  // A reply an AI app wrote (T-469) becomes a reply draft on the open message, with
  // the text on top. It is only a draft: nothing is sent. It waits while a draft
  // with text is open, so no typed text is lost, and until a message is open.
  $effect(() => {
    const waiting = composeRequest.pending();
    if (waiting === null || !ready?.body || store.accountsState !== "ready") return;
    if (store.compose?.dirty) return;
    untrack(() => {
      if (!store.startCompose("reply")) return;
      const draft = store.compose;
      if (draft) draft.text = `${waiting}\n\n${draft.text}`;
      composeRequest.take();
    });
  });
  // List actions act on every chosen conversation; with none chosen, on the open
  // one (T-360). A single chosen conversation is the one acted on, even when
  // another is open, so the highlighted row and the action always agree.
  const acted = $derived<MailRow[]>(
    store.selected.size > 0 ? store.selectedRows() : store.actionRows(),
  );
  const lead = $derived(row ?? acted[0] ?? null);
  // Compose works on one message, so it waits while several conversations are chosen.
  const several = $derived(store.selected.size > 1);
  const showSetup = $derived(
    store.view === "add" || (store.accountsState === "ready" && store.accounts.length === 0),
  );
  // The source view lives in the detail column, so it shows the column even with no message open (T-363).
  const detailShown = $derived(
    store.compose !== null || store.open !== null || sourceView !== null || rulesFor !== null,
  );
  const title = $derived.by(() => {
    if (store.showScheduled) return m.mail_scheduled();
    const saved = store.savedSearches.find((search) => search.id === store.savedSearch);
    if (saved) return saved.name;
    const current = store.current;
    if (current.combined) return m.mail_all_inboxes();
    return current.folder ? folderLabel(current.folder) : "";
  });

  const moveEntries = $derived.by((): MenuEntry[] => {
    if (!lead) return [];
    return store
      .foldersOf(lead.account)
      .filter((folder) => folder.path !== lead.folder)
      .map((folder) => ({ kind: "item", id: folder.path, label: folderLabel(folder) }));
  });

  // Snooze (T-711): the times are read again each time the menu opens and when one is chosen.
  let snoozeNow = $state(new Date());
  const snoozeEntries = $derived.by((): MenuEntry[] => {
    const disabled = !store.canSnooze(acted);
    return [
      { kind: "heading", label: m.mail_snooze_heading() },
      ...laterChoices(snoozeNow, "today").map((choice) => ({
        kind: "item" as const,
        id: choice.id,
        label: choice.label,
        description: choice.when,
        disabled,
      })),
      { kind: "separator" },
      { kind: "item", id: "pick", label: m.mail_snooze_pick(), disabled },
    ];
  });
  let snoozeAsk = $state.raw<{
    anchor: HTMLElement;
    rows: MailRow[];
    error: string;
  } | null>(null);

  function chooseSnooze(id: string, anchor: HTMLElement | null) {
    const rows = [...acted];
    if (!rows.length) return;
    if (id === "pick") {
      if (!anchor) return;
      const soon = new Date(Date.now() + 60 * 60 * 1000);
      snoozeAsk = { anchor, rows, error: "" };
      pickedSnooze = localInputValue(soon);
      return;
    }
    const choice = laterChoices(new Date(), "today").find((candidate) => candidate.id === id);
    if (choice) void store.snooze(rows, choice.at);
  }
  let pickedSnooze = $state("");

  async function snoozePicked(value: string) {
    const ask = snoozeAsk;
    if (!ask) return;
    const at = new Date(value);
    if (Number.isNaN(at.getTime()) || at.getTime() < Date.now() + 60 * 1000) {
      snoozeAsk = { ...ask, error: m.mail_snooze_past() };
      return;
    }
    const done = await store.snooze(ask.rows, at);
    if (snoozeAsk !== ask) return;
    snoozeAsk = done ? null : { ...ask, error: reasonText(store.notice?.error ?? "internal") };
  }

  function onsearch(value: string) {
    store.searchText = value;
    clearTimeout(searchTimer);
    // Saved hits answer at once (T-415); the pause only spares the server typing.
    searchTimer = setTimeout(() => void store.search(value), 200);
  }

  function clearSearch() {
    clearTimeout(searchTimer);
    store.searchText = "";
    void store.search("");
  }

  async function added(accounts: AddedAccounts) {
    // The calendar half of the same sign-in reports itself through Calendar's own events.
    if (accounts.mail) await store.accountAdded(accounts.mail);
    store.view = "mail";
  }

  function openThread(thread: MailThread, selectedRow?: MailRow) {
    const row = selectedRow ?? thread.latest;
    // A draft opens to be written on, saved again or sent (T-743).
    if (store.isDrafts(row.account, row.folder)) {
      void store.resumeDraft(row);
      return;
    }
    if (store.open?.row.key !== row.key) void store.openRow(row);
    store.closeCompose();
    if (selectedRow) reading?.scrollToMessage(row.key);
  }

  /** Opens the neighbour of the open conversation, or the first one. */
  function step(delta: 1 | -1) {
    const threads = store.threads;
    if (!threads.length) return;
    const at = threads.findIndex((t) => t.rows.some((r) => r.key === store.open?.row.key));
    const next = threads[at < 0 ? 0 : Math.min(threads.length - 1, Math.max(0, at + delta))];
    if (!next) return;
    openThread(next);
    list?.reveal(next);
  }

  function act(action: MailShortcut) {
    switch (action) {
      case "next":
        return step(1);
      case "previous":
        return step(-1);
      case "compose":
        return void store.startCompose("new");
      case "search":
        return searchField?.focus();
      case "sync":
        return void store.sync();
    }
    if (action === "reply" || action === "reply_all" || action === "forward") {
      // Compose works on one message: with several conversations chosen it does nothing.
      if (!row || several) return;
      return void store.startCompose(action);
    }
    if (!lead || !acted.length) return;
    switch (action) {
      case "toggle_read":
        return void store.setSeen(acted, !lead.message.flags.seen);
      case "toggle_flag":
        return void store.setFlagged(acted, !lead.message.flags.flagged);
      case "archive":
        return void store.moveToRole(acted, "archive");
      case "junk":
        return void store.moveToRole(acted, "junk");
      case "delete":
        return void store.remove(acted);
    }
  }

  /** Shortcuts that act on the chosen rows and open nothing (T-765). */
  const ROW_ACTIONS: readonly MailShortcut[] = [
    "toggle_read",
    "toggle_flag",
    "archive",
    "junk",
    "delete",
  ];
  const inMessageList = (target: EventTarget | null) =>
    target instanceof Element && target.closest(".listcol [role=listbox]") !== null;

  function onkeydown(event: KeyboardEvent) {
    // The source dialog and a folder prompt keep their own keys; the message keys wait.
    if (store.view !== "mail" || sourceView || folderAsk || searchAsk || snoozeAsk) return;
    // An open menu (Move, Ask AI) keeps its own arrows, letters and Enter.
    if (event.target instanceof Element && event.target.closest("[role=menu]")) return;
    const action = shortcutFor(event);
    if (!action) return;
    // While a message is being written the keys wait, except the actions on the
    // chosen rows from a row of the list: a draft opened from Drafts can be
    // deleted with the Delete key, as any other message (T-765).
    if (store.compose && !(ROW_ACTIONS.includes(action) && inMessageList(event.target))) return;
    event.preventDefault();
    act(action);
  }

  function dropped(keys: string[], account: string, folder: string) {
    const wanted = new Set(keys);
    const rows = store.rows.filter((r) => wanted.has(r.key) && r.account === account);
    if (rows.length) void store.move(rows, folder);
  }

  const selectedRows = (): MailRow[] => (row ? [row] : []);

  function flashNotice(text: string) {
    flash = text;
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => (flash = null), 2000);
  }

  // Pop out (T-714): Mail stays here by default; a message or a message being
  // written can move to a window of its own.
  // The host answers once the window is made, or that it could not be
  // (T-754); until then a second press opens no second window.
  let poppingOut = false;

  async function popOutCompose() {
    const compose = store.compose;
    if (!compose?.movable || poppingOut) return;
    poppingOut = true;
    const opened = await commands
      .mailPopOut({ kind: "compose", compose: compose.handOff() })
      .catch(() => false)
      .finally(() => (poppingOut = false));
    if (!opened) flashNotice(m.mail_pop_out_failed());
    else if (store.compose === compose) store.releaseCompose();
  }

  async function popOutMessage() {
    const open = store.open;
    if (!open || poppingOut) return;
    const { account, folder, message } = open.row;
    poppingOut = true;
    const opened = await commands
      .mailPopOut({ kind: "message", account, folder, message })
      .catch(() => false)
      .finally(() => (poppingOut = false));
    if (!opened) flashNotice(m.mail_pop_out_failed());
  }

  /** Copies text and says so, or says that the clipboard refused it. */
  async function copyText(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      flashNotice(m.assist_copied());
    } catch {
      flashNotice(m.mail_notice_failed({ reason: reasonText("internal") }));
    }
  }

  /** Prints one message (T-709): it is opened first, then its reading pane is printed. */
  async function printOpen(target: MailRow) {
    if (store.open?.row.key !== target.key || store.open.state !== "ready") {
      await store.openRow(target);
    }
    if (store.open?.row.key !== target.key || store.open.state !== "ready") return;
    await tick();
    const pane = document.querySelector<HTMLElement>("[data-mail-reading]");
    // Printing loads its part on first use: few open Mail to print (budget, batch16).
    if (pane) (await import("../lib/print")).printMessage(pane);
  }

  /** What an event made from a message says (T-713): who wrote it, when, and its text. */
  async function messageNotes(target: MailRow) {
    if (store.open?.row.key !== target.key || store.open.state !== "ready") {
      await store.openRow(target);
    }
    const ready = store.open?.row.key === target.key && store.open.state === "ready";
    const body = ready ? store.open?.body : null;
    // An HTML-only message gives its words; DOMParser builds an inert document.
    const text =
      body?.text ??
      (body?.html
        ? (new DOMParser().parseFromString(body.html, "text/html").body.textContent ?? "")
        : target.message.snippet);
    const from = formatAddresses(target.message.from);
    const sent = target.message.date ? formatDateTime(new Date(target.message.date * 1000)) : "";
    return [m.mail_event_from({ from, when: sent }), "", text.trim()].join("\n");
  }

  /** Opens Calendar's editor with a new event filled in from one message (T-713). */
  async function createEvent(target: MailRow) {
    const description = await messageNotes(target);
    // Loaded on use, so Mail's own chunk does not carry Calendar's request or Tasks.
    const { newEvent } = await import("$domain/calendar-link");
    newEvent.open({ summary: target.message.subject || m.mail_no_subject(), description });
  }

  /** Adds a task to the Tasks inbox named after one message (T-713). */
  async function createTask(target: MailRow) {
    const idProfile = activeProfile;
    if (!idProfile) return;
    const title = (target.message.subject || m.mail_no_subject()).trim();
    const { taskSession } = await import("$domain/resources");
    const id = await taskSession(idProfile, "mail")
      .create({ title, inbox: true })
      .catch(() => null);
    flashNotice(id ? m.mail_task_added({ title }) : m.mail_task_failed());
  }

  /** Saves one message as an .eml file through the native save dialog (T-709). */
  async function exportEml(target: MailRow) {
    const outcome = await store.exportEml(target);
    if (outcome === "saved") flashNotice(m.mail_export_eml_saved());
  }

  /** Opens the read-only source of one message; a newer request wins over an older answer. */
  async function viewSource(target: MailRow) {
    const seq = ++sourceSeq;
    const threadKey = store.threads.find((t) => t.rows.some((r) => r.key === target.key))?.key;
    sourceOpener = threadKey
      ? document.querySelector<HTMLElement>(`[data-thread="${CSS.escape(threadKey)}"]`)
      : null;
    sourceView = { state: "loading" };
    void tick().then(() => sourceClose?.focus());
    const outcome = await store.source(target);
    if (seq !== sourceSeq) return;
    sourceView = outcome.ok
      ? { state: "ready", text: outcome.value.text, truncated: outcome.value.truncated }
      : { state: "failed", error: outcome.error };
  }

  function closeSource() {
    sourceSeq++;
    sourceView = null;
    // The list comes back with the column on a narrow window, so focus after it renders.
    const opener = sourceOpener;
    sourceOpener = null;
    void tick().then(() => {
      if (opener?.isConnected) opener.focus();
    });
  }

  /** Opens the filter rules for one account (or the first) over the reading pane. */
  function openRules(account: string) {
    rulesOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    rulesFor = account;
    void tick().then(() => rulesClose?.focus());
  }

  function closeRules() {
    rulesFor = null;
    const opener = rulesOpener;
    rulesOpener = null;
    void tick().then(() => {
      if (opener?.isConnected) opener.focus();
    });
  }

  function rulesKeys(event: KeyboardEvent) {
    // A Select or suggestion list closes itself first; only a plain Escape leaves.
    if (event.key !== "Escape" || event.defaultPrevented || event.isComposing) return;
    event.preventDefault();
    closeRules();
  }

  function sourceKeys(event: KeyboardEvent & { currentTarget: HTMLDivElement }) {
    if (event.key === "Escape") {
      event.preventDefault();
      closeSource();
      return;
    }
    if (event.key !== "Tab") return;
    // Tab stays inside the dialog: it wraps between its buttons and the text.
    const stops = [
      ...event.currentTarget.querySelectorAll<HTMLElement>("button:not(:disabled), .source-text"),
    ];
    const first = stops[0];
    const last = stops.at(-1);
    if (!first || !last) return;
    const active = document.activeElement;
    const inside = active instanceof HTMLElement && stops.includes(active);
    if (event.shiftKey && (!inside || active === first)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (!inside || active === last)) {
      event.preventDefault();
      first.focus();
    }
  }

  /**
   * The message menu (T-363). Each entry makes the same store call as the toolbar,
   * on the rows the menu was opened for. Reply, forward and the source work on one
   * message: the newest of its conversation.
   */
  async function menuAction(id: string, rows: MailRow[]) {
    const first = rows[0];
    if (!first) return;
    const latest =
      store.threads.find((t) => t.rows.some((r) => r.key === first.key))?.latest ?? first;
    const moveTo = "message.move:";
    const copyTo = "message.copy:";
    if (id.startsWith(moveTo)) {
      void store.move(rows, id.slice(moveTo.length));
      return;
    }
    if (id.startsWith(copyTo)) {
      void store.copy(rows, { account: first.account, folder: id.slice(copyTo.length) });
      return;
    }
    const ask = "message.ask.";
    if (id.startsWith(ask)) {
      // The Ask panel works on the open message, as the toolbar does: the chosen
      // message is opened first, the same way Reply does.
      if (store.open?.row.key !== latest.key || store.open.state !== "ready") {
        await store.openRow(latest);
      }
      askAi(id.slice(ask.length) as AskRequest["preset"]);
      return;
    }
    switch (id) {
      case "message.reply":
      case "message.reply_all":
      case "message.forward": {
        // Compose needs its message open: a row that is not open is opened first.
        if (store.selected.size > 1) return;
        if (store.open?.row.key !== latest.key || store.open.state !== "ready") {
          await store.openRow(latest);
        }
        if (store.open?.row.key !== latest.key) return;
        store.startCompose(id.slice("message.".length) as "reply" | "reply_all" | "forward");
        return;
      }
      case "message.toggle_read":
        void store.setSeen(rows, !first.message.flags.seen);
        return;
      case "message.toggle_flag":
        void store.setFlagged(rows, !first.message.flags.flagged);
        return;
      case "message.archive":
        void store.moveToRole(rows, "archive");
        return;
      case "message.junk":
        void store.moveToRole(rows, "junk");
        return;
      case "message.delete":
        void store.remove(rows);
        return;
      case "message.copy_sender": {
        const address = first.message.from[0]?.email;
        if (address) await copyText(address);
        return;
      }
      case "message.view_source":
        void viewSource(latest);
        return;
      case "message.print":
        void printOpen(latest);
        return;
      case "message.export_eml":
        void exportEml(latest);
        return;
      case "message.create_event":
        void createEvent(latest);
        return;
      case "message.create_task":
        void createTask(latest);
        return;
    }
  }

  /** Gives the menu trigger inside `box` the shared tooltip, keeping its own name. */
  type Tip = string | { label: string; keys?: string };
  const tipOf = (tip: Tip) => (typeof tip === "string" ? { label: tip } : tip);
  function triggerTooltip(box: HTMLElement, tip: Tip) {
    const button = box.querySelector<HTMLElement>("button");
    if (!button) return;
    const handle = tooltip(button, tipOf(tip));
    return {
      update: (next: Tip) => handle.update(tipOf(next)),
      destroy: () => handle.destroy(),
    };
  }

  // The folder menu (T-365). A name or a yes opens FolderPrompt over the folder's row;
  // an action that needs no answer runs at once. Failures stay on the store's notice.
  type FolderAsk = {
    kind: "name" | "confirm";
    title: string;
    value: string;
    confirmLabel: string;
    danger: boolean;
    anchor: HTMLElement;
    error: string;
    answer: (value: string) => Promise<boolean>;
  };
  let folderAsk = $state.raw<FolderAsk | null>(null);

  function askFolder(ask: Omit<FolderAsk, "error">) {
    folderAsk = { ...ask, error: "" };
  }

  /** A prompt that was answered closes; one the server refused stays open with the reason. */
  async function answerFolderAsk(value: string) {
    const ask = folderAsk;
    if (!ask) return;
    const done = await ask.answer(value);
    if (folderAsk !== ask) return;
    folderAsk = done ? null : { ...ask, error: reasonText(store.notice?.error ?? "internal") };
  }

  // Saving the search as a sidebar folder (T-701): a name, then it opens.
  let searchAsk = $state.raw<{ anchor: HTMLElement; error: string } | null>(null);
  const filterNames = {
    all: m.mail_filter_all,
    unread: m.mail_filter_unread,
    flagged: m.mail_filter_flagged,
    attachments: m.mail_filter_attachments,
  };
  const suggestedName = () =>
    (store.searchText.trim() || filterNames[store.listFilter]()).slice(0, MAX_SEARCH_NAME);

  async function saveSearch(name: string) {
    const ask = searchAsk;
    if (!ask || !name.trim()) return;
    const done = await store.saveSearch(name);
    if (searchAsk !== ask) return;
    searchAsk = done ? null : { ...ask, error: reasonText(store.notice?.error ?? "internal") };
  }

  async function askDelete(account: string, folder: MailFolderV1, anchor: HTMLElement) {
    const impact = await store.deleteImpact(account, folder.path);
    if (!impact.ok) {
      store.notice = { action: "folder", error: impact.error };
      return;
    }
    askFolder({
      kind: "confirm",
      value: "",
      title: m.mail_folder_prompt_delete_confirm({
        name: folderLabel(folder),
        messages: impact.value.messages,
        folders: impact.value.subfolders,
      }),
      confirmLabel: m.mail_menu_delete_folder(),
      danger: true,
      anchor,
      answer: () => store.deleteFolder(account, folder.path, true),
    });
  }

  /** The account menu (T-366): refresh, collapse or expand, Account settings, and removal after a yes. */
  function accountAction(id: string, account: MailAccountV1, anchor: HTMLElement) {
    switch (id) {
      case "account.refresh":
        void store.sync();
        return;
      case "account.toggle":
        folderFold.toggleAccount(account.id);
        return;
      case "account.rules":
        openRules(account.id);
        return;
      case "account.settings":
        onopenaccounts?.();
        return;
      case "account.remove":
        askFolder({
          kind: "confirm",
          value: "",
          title: m.mail_settings_remove_confirm({ email: account.email }),
          confirmLabel: m.mail_settings_remove_yes(),
          danger: true,
          anchor,
          answer: () => store.removeAccount(account.id),
        });
        return;
    }
  }

  function folderAction(id: string, account: string, folder: MailFolderV1, anchor: HTMLElement) {
    const path = folder.path;
    const movePrefix = "folder.move:";
    if (id.startsWith(movePrefix)) {
      // The top level is the empty target.
      void store.moveFolder(account, path, id.slice(movePrefix.length) || null);
      return;
    }
    switch (id) {
      case "folder.mark_read":
        void store.markFolderRead(account, path);
        return;
      case "folder.refresh":
        void store.sync();
        return;
      case "folder.new":
      case "folder.new_sub":
        askFolder({
          kind: "name",
          title: m.mail_folder_prompt_new(),
          value: "",
          confirmLabel: m.mail_folder_prompt_create(),
          danger: false,
          anchor,
          answer: async (name) =>
            (await store.createFolder(
              account,
              id === "folder.new_sub" ? path : null,
              name.trim(),
            )) !== null,
        });
        return;
      case "folder.rename":
        askFolder({
          kind: "name",
          title: m.mail_folder_prompt_rename(),
          value: folder.name,
          confirmLabel: m.mail_menu_rename(),
          danger: false,
          anchor,
          answer: async (name) => (await store.renameFolder(account, path, name.trim())) !== null,
        });
        return;
      case "folder.delete":
        void askDelete(account, folder, anchor);
        return;
      case "folder.empty":
        // The count the person confirms is the count the server is asked to empty.
        askFolder({
          kind: "confirm",
          value: "",
          title: m.mail_folder_prompt_empty_confirm({
            count: folder.total,
            name: folderLabel(folder),
          }),
          confirmLabel:
            folder.role === "trash" ? m.mail_menu_empty_trash() : m.mail_menu_empty_junk(),
          danger: true,
          anchor,
          answer: async () => (await store.emptyFolder(account, path, folder.total)) !== null,
        });
        return;
    }
  }

  // Ask AI (T-454): offered only while AI is on, outside a private window, and
  // an AI app on this PC is installed and signed in. Choosing an action hands
  // the Ask panel the preset and the ids of the mail; it reads nothing here.
  const aiApps = new AiApps();
  onMount(() => {
    void aiApps.scan(false);
    return () => aiApps.dispose();
  });
  const aiUsable = $derived(
    preferences.aiEnabled() &&
      tabs.profile()?.kind !== "incognito" &&
      !!aiApps.apps?.some((app) => app.state === "ready"),
  );
  const askEntries = $derived<MenuEntry[]>([
    { kind: "item", id: "summarize", label: m.assist_suggest_summarize() },
    { kind: "item", id: "draft_reply", label: m.assist_mail_menu_draft_reply() },
    { kind: "item", id: "translate", label: m.assist_mail_menu_translate() },
    { kind: "item", id: "explain", label: m.assist_mail_menu_explain() },
    { kind: "item", id: "extract", label: m.assist_mail_menu_extract() },
    { kind: "item", id: "suggest", label: m.assist_mail_menu_suggest() },
    { kind: "item", id: "sort_label", label: m.assist_mail_menu_sort_label() },
    { kind: "item", id: "find", label: m.assist_mail_menu_find() },
  ]);

  /** The one place a Mail AI action starts, from the toolbar or a menu row. */
  function askAi(preset: AskRequest["preset"]) {
    if (!aiUsable) return;
    if (preset === "find") {
      const cached = store.threads.flatMap((t) => t.rows);
      const mail = mailAskRefs({ open: null, threadRows: [], selectedRows: cached });
      if (!mail) return;
      askRequest.set({ preset, mail: { ...mail, scope: "selection" } });
      tools.open("ai");
      return;
    }
    const open = row;
    if (!open) return;
    const thread = store.threads.find((t) => t.rows.some((r) => r.key === open.key));
    const mail = mailAskRefs({
      open: { row: open },
      threadRows: thread?.rows ?? [],
      selectedRows: selectedRows(),
    });
    if (!mail) return;
    const bounded = preset === "sort_label" ? { ...mail, scope: "selection" as const } : mail;
    askRequest.set({ preset, mail: bounded });
    tools.open("ai");
  }
</script>

<!-- Keys work with focus anywhere on the page, including after the focused row left. -->
<svelte:window {onkeydown} />

<section class="page" aria-label={m.mode_mail()} bind:clientWidth={pageWidth}>
  {#if store.accountsState === "idle" || store.accountsState === "loading"}
    <p class="center" role="status">{m.mail_loading()}</p>
  {:else if store.accountsState === "failed"}
    <div class="center" role="alert">
      <p>{m.mail_page_failed()}</p>
      <Button onclick={() => void store.loadAccounts()}>{m.mail_retry()}</Button>
    </div>
  {:else if showSetup}
    <div class="scroll">
      <AddAccountForm
        colourSeed={store.accounts.length}
        options={{
          focus: "mail",
          known: () => store.accounts.map((account) => account.email),
        }}
        onadded={(accounts) => void added(accounts)}
        oncancel={store.accounts.length ? () => (store.view = "mail") : undefined}
      />
    </div>
  {:else}
    <div class="mail" data-detail={detailShown}>
      <aside class="side" data-compact={sideCompact || undefined}>
        {#if sideCompact}
          <div
            class="rail"
            role="toolbar"
            aria-orientation="vertical"
            aria-label={m.mail_folders()}
          >
            <IconButton
              icon={SidebarLeftIcon}
              label={m.mail_sidebar_expand()}
              onclick={toggleSide}
            />
            <IconButton
              icon={PencilEdit02Icon}
              label={tip(m.mail_action_new(), KEYS.compose)}
              onclick={() => store.startCompose("new")}
            />
            <IconButton
              icon={Refresh01Icon}
              label={tip(m.mail_sync(), KEYS.sync)}
              pending={store.syncing}
              onclick={() => void store.sync()}
            />
            <span class="rail-rule" aria-hidden="true"></span>
            <IconButton
              icon={Mail01Icon}
              label={m.mail_all_inboxes()}
              active={store.selection.account === ALL_INBOXES}
              onclick={() => void store.select(ALL_INBOXES, "INBOX")}
            />
            {#each railFolders as { folder, icon } (folder.path)}
              <IconButton
                {icon}
                label={folder.unread > 0
                  ? `${folderLabel(folder)} (${folder.unread})`
                  : folderLabel(folder)}
                active={store.selection.account === railAccount &&
                  store.selection.folder === folder.path}
                onclick={() => railAccount && void store.select(railAccount, folder.path)}
              />
            {/each}
          </div>
        {:else}
          <div class="side-head">
            <div class="compose-button">
              <Button
                variant="primary"
                title={tip(m.mail_action_new(), KEYS.compose)}
                onclick={() => store.startCompose("new")}
              >
                <Icon icon={PencilEdit02Icon} size={16} />
                {m.mail_action_new()}
              </Button>
            </div>
            <IconButton
              icon={Refresh01Icon}
              label={tip(m.mail_sync(), KEYS.sync)}
              pending={store.syncing}
              onclick={() => void store.sync()}
            />
            <IconButton
              icon={FilterMailCircleIcon}
              label={m.mail_menu_rules()}
              onclick={() => openRules(store.selection.account)}
            />
            <IconButton
              icon={UserAdd01Icon}
              label={m.mail_settings_add()}
              onclick={() => (store.view = "add")}
            />
            <IconButton
              icon={SidebarLeftIcon}
              label={m.mail_sidebar_collapse()}
              onclick={toggleSide}
            />
          </div>
          <FolderTree
            {store}
            ondropmessages={dropped}
            onmenu={folderAction}
            onaccountmenu={accountAction}
            onpassword={askPassword}
          />
          {#key folderAsk}
            {#if folderAsk}
              <!-- Loaded on first use; it floats over the folder's row. -->
              {#await loadFolderPrompt() then { default: FolderPrompt }}<FolderPrompt
                  kind={folderAsk.kind}
                  title={folderAsk.title}
                  value={folderAsk.value}
                  confirmLabel={folderAsk.confirmLabel}
                  danger={folderAsk.danger}
                  anchor={folderAsk.anchor}
                  error={folderAsk.error}
                  onsubmit={(value) => void answerFolderAsk(value)}
                  oncancel={() => (folderAsk = null)}
                />{/await}
            {/if}
          {/key}
        {/if}
      </aside>

      <div class="listcol">
        <div class="list-head">
          <h2>{title}</h2>
          {#if store.offline}
            <p class="offline" role="status" title={m.mail_offline_hint()}>
              {m.mail_offline_badge()}
            </p>
          {/if}
          <div class="search-box" bind:this={searchBox}>
            <SearchField
              label={store.searchAll ? m.mail_search_everywhere() : m.mail_search()}
              placeholder={store.searchAll ? m.mail_search_everywhere() : m.mail_search()}
              inputProps={{ title: m.mail_search_operators() }}
              size="page"
              value={store.searchText}
              bind:ref={searchField}
              oninput={onsearch}
              onsubmit={(value) => {
                clearTimeout(searchTimer);
                void store.search(value);
              }}
            >
              {#snippet trail()}
                <button
                  type="button"
                  class="search-filter"
                  bind:this={filterButton}
                  aria-label={filterCount
                    ? m.mail_search_filter_count({ count: filterCount })
                    : m.mail_search_filter()}
                  title={m.mail_search_filter()}
                  aria-haspopup="dialog"
                  aria-expanded={filterOpen}
                  aria-pressed={filterCount > 0}
                  onclick={() => (filterOpen = !filterOpen)}
                >
                  <Icon icon={FilterHorizontalIcon} size={16} />
                  <span
                    class="filter-count"
                    aria-hidden="true"
                    data-shown={filterCount > 0 || undefined}>{filterCount || ""}</span
                  >
                </button>
              {/snippet}
            </SearchField>
            {#if filterOpen}
              <!-- Loaded on first use; it floats over the list, so nothing moves. -->
              {#await import("./SearchFilterPanel.svelte") then { default: SearchFilterPanel }}
                <SearchFilterPanel {store} onclose={closeFilter} />
              {/await}
            {/if}
          </div>
          {#if store.searchText}
            <div class="search-tools">
              <Button
                variant="ghost"
                size="compact"
                aria-pressed={store.searchAll}
                onclick={() => store.setSearchAll(!store.searchAll)}
                >{m.mail_search_all_folders()}</Button
              >
              <Button variant="ghost" size="compact" onclick={clearSearch}
                >{m.mail_search_clear()}</Button
              >
            </div>
          {/if}
        </div>
        {#if store.showScheduled}
          {#await import("./ScheduledList.svelte") then { default: ScheduledList }}
            <ScheduledList {store} />
          {/await}
        {:else}
          <MessageList
            {store}
            bind:this={list}
            onopen={openThread}
            onmenu={menuAction}
            onsavesearch={(anchor) => (searchAsk = { anchor, error: "" })}
            aiRows={aiUsable}
            taskRows={Boolean(activeProfile)}
          />
        {/if}
        {#if searchAsk}
          {#await loadFolderPrompt() then { default: FolderPrompt }}<FolderPrompt
              kind="name"
              title={m.mail_saved_search_name()}
              value={suggestedName()}
              confirmLabel={m.mail_saved_search_save_yes()}
              anchor={searchAsk.anchor}
              error={searchAsk.error}
              onsubmit={(value) => void saveSearch(value)}
              oncancel={() => (searchAsk = null)}
            />{/await}
        {/if}
      </div>

      <div class="detail">
        <div class="bar" role="toolbar" aria-label={m.mail_actions()}>
          <Button
            class="back"
            variant="ghost"
            size="compact"
            onclick={() => {
              store.close();
              store.closeCompose();
            }}
          >
            <Icon icon={ArrowLeft01Icon} size={16} />
            {m.mail_settings_back()}
          </Button>
          <span
            class="reply"
            use:triggerTooltip={{ label: m.mail_action_reply(), keys: KEYS.reply }}
          >
            <Button
              variant="ghost"
              size="compact"
              disabled={!row || several}
              onclick={() => store.startCompose("reply")}
            >
              <Icon icon={MailReply01Icon} size={16} />
              {m.mail_action_reply()}
            </Button>
          </span>
          <IconButton
            icon={MailReplyAll01Icon}
            label={m.mail_action_reply_all()}
            keys={KEYS.reply_all}
            disabled={!row || several}
            onclick={() => store.startCompose("reply_all")}
          />
          <IconButton
            icon={Forward01Icon}
            label={m.mail_action_forward()}
            keys={KEYS.forward}
            disabled={!row || several}
            onclick={() => store.startCompose("forward")}
          />
          <span class="gap"></span>
          <IconButton
            icon={lead?.message.flags.seen === false ? MailOpen01Icon : MailRemove01Icon}
            label={lead?.message.flags.seen === false
              ? m.mail_action_mark_read()
              : m.mail_action_mark_unread()}
            keys={KEYS.toggle_read}
            disabled={!acted.length || acted.some((r) => store.isPending(r.key))}
            onclick={() => lead && void store.setSeen(acted, !lead.message.flags.seen)}
          />
          <IconButton
            icon={Flag01Icon}
            label={lead?.message.flags.flagged ? m.mail_action_unflag() : m.mail_action_flag()}
            keys={KEYS.toggle_flag}
            active={lead?.message.flags.flagged ?? false}
            disabled={!acted.length || acted.some((r) => store.isPending(r.key))}
            onclick={() => lead && void store.setFlagged(acted, !lead.message.flags.flagged)}
          />
          <IconButton
            icon={Archive02Icon}
            label={m.mail_action_archive()}
            keys={KEYS.archive}
            disabled={!acted.length}
            onclick={() => void store.moveToRole(acted, "archive")}
          />
          <span class="move-tip" use:triggerTooltip={m.mail_snooze()} bind:this={snoozeTrigger}>
            <Menu
              label={m.mail_snooze()}
              entries={snoozeEntries}
              align="end"
              triggerClass="mail-move mail-snooze"
              onopenchange={(open) => open && (snoozeNow = new Date())}
              onselect={(id) => chooseSnooze(id, snoozeTrigger ?? null)}
            >
              {#snippet trigger()}<Icon icon={AlarmClockIcon} size={16} />{/snippet}
            </Menu>
          </span>
          <!-- The trigger is drawn inside Menu; this box adds no layout and only
               gives that button the shared tooltip (T-339). -->
          <span class="move-tip" use:triggerTooltip={m.mail_action_move()}>
            <Menu
              label={m.mail_action_move()}
              entries={[{ kind: "heading", label: m.mail_move_heading() }, ...moveEntries]}
              align="end"
              triggerClass="mail-move"
              onselect={(path) => void store.move(acted, path)}
            >
              {#snippet trigger()}<Icon icon={FolderTransferIcon} size={16} />{/snippet}
            </Menu>
          </span>
          <IconButton
            icon={SpamIcon}
            label={m.mail_action_junk()}
            keys={KEYS.junk}
            disabled={!acted.length}
            onclick={() => void store.moveToRole(acted, "junk")}
          />
          <IconButton
            icon={Delete02Icon}
            label={m.mail_action_delete()}
            keys={KEYS.delete}
            disabled={!acted.length}
            onclick={() => void store.remove(acted)}
          />
          <!-- A slot of its own size is always there, so nothing in the bar
               moves when the AI becomes usable or a message opens. -->
          <span class="ask-slot" data-ask-slot>
            {#if aiUsable && row}<span class="move-tip" use:triggerTooltip={m.assist_mail_ask()}
                ><Menu
                  label={m.assist_mail_ask()}
                  entries={askEntries}
                  align="end"
                  triggerClass="mail-move mail-ask"
                  onselect={(id) => askAi(id as AskRequest["preset"])}
                >
                  {#snippet trigger()}<Icon icon={SparklesIcon} size={16} />{/snippet}
                </Menu></span
              >{:else if aiUsable}<IconButton
                icon={SparklesIcon}
                label={m.assist_mail_ask()}
                disabled
              />{/if}
          </span>
        </div>

        {#if snoozeAsk}
          {#key snoozeAsk.anchor}
            {#await loadFolderPrompt() then { default: FolderPrompt }}<FolderPrompt
                kind="name"
                title={m.mail_snooze_pick_title()}
                fieldType="datetime-local"
                fieldLabel={m.mail_snooze_pick_label()}
                value={pickedSnooze}
                confirmLabel={m.mail_snooze()}
                anchor={snoozeAsk.anchor}
                error={snoozeAsk.error}
                onsubmit={(value) => void snoozePicked(value)}
                oncancel={() => (snoozeAsk = null)}
              />{/await}
          {/key}
        {/if}
        {#if store.notice}
          <div class="notice" role="alert">
            <span>{m.mail_notice_failed({ reason: reasonText(store.notice.error) })}</span>
            <Button variant="ghost" size="compact" onclick={() => store.dismissNotice()}
              >{m.mail_dismiss()}</Button
            >
          </div>
        {/if}

        {#if store.pendingLink && store.compose}
          <div class="confirm" role="alertdialog" aria-labelledby="mail-link-title">
            <p id="mail-link-title">{m.mail_link_compose_title()}</p>
            <div class="actions">
              <Button
                variant="primary"
                disabled={store.compose.busy}
                onclick={() => void store.acceptPendingLink(true)}
                >{m.mail_link_compose_save()}</Button
              >
              <Button
                variant="danger"
                disabled={store.compose.busy}
                onclick={() => void store.acceptPendingLink(false)}
                >{m.mail_link_compose_discard()}</Button
              >
              <Button bind:ref={keepLink} onclick={() => store.dismissPendingLink()}
                >{m.mail_link_compose_keep()}</Button
              >
            </div>
          </div>
        {/if}

        {#if store.permanentDelete}
          <div class="confirm" role="alertdialog" aria-labelledby="mail-delete-title">
            <p id="mail-delete-title">{m.mail_delete_forever_title()}</p>
            <div class="actions">
              <Button variant="danger" onclick={() => void store.confirmPermanentDelete()}
                >{m.mail_delete_forever_confirm()}</Button
              >
              <Button bind:ref={keepMessages} onclick={() => store.cancelPermanentDelete()}
                >{m.mail_delete_forever_cancel()}</Button
              >
            </div>
          </div>
        {/if}

        <!-- Laid over the reading pane (zero height in the column), so nothing moves. -->
        {#if sourceView}
          <div
            class="source"
            role="dialog"
            tabindex="-1"
            aria-labelledby="mail-source-title"
            onkeydown={sourceKeys}
          >
            <div class="source-head">
              <h3 id="mail-source-title">{m.mail_menu_view_source()}</h3>
              <div class="actions">
                <Button
                  variant="ghost"
                  size="compact"
                  disabled={sourceView.state !== "ready"}
                  onclick={() => {
                    if (sourceView?.state === "ready") void copyText(sourceView.text);
                  }}>{m.assist_copy()}</Button
                >
                <Button bind:ref={sourceClose} variant="ghost" size="compact" onclick={closeSource}
                  >{m.panel_close()}</Button
                >
              </div>
            </div>
            {#if sourceView.state === "loading"}
              <p class="source-state" role="status">{m.mail_loading()}</p>
            {:else if sourceView.state === "failed"}
              <p class="source-state" role="alert">
                {m.mail_notice_failed({ reason: reasonText(sourceView.error) })}
              </p>
            {:else}
              {#if sourceView.truncated}<p class="banner" role="status">
                  {m.mail_truncated()}
                </p>{/if}
              <div
                class="source-text"
                tabindex="0"
                role="textbox"
                aria-readonly="true"
                aria-multiline="true"
                aria-label={m.mail_menu_view_source()}
              >
                {sourceView.text}
              </div>
            {/if}
          </div>
        {/if}
        {#if rulesFor !== null}
          <div
            class="source rules-sheet"
            role="dialog"
            tabindex="-1"
            aria-label={m.mail_menu_rules()}
            onkeydown={rulesKeys}
          >
            <div class="source-head">
              <span></span>
              <Button bind:ref={rulesClose} variant="ghost" size="compact" onclick={closeRules}
                >{m.panel_close()}</Button
              >
            </div>
            <div class="rules-body">
              {#await import("./RuleEditor.svelte") then { default: RuleEditor }}
                <RuleEditor {store} initial={rulesFor} />
              {/await}
            </div>
          </div>
        {/if}
        {#if store.compose}
          <ComposePane
            {store}
            compose={store.compose}
            onclose={() => store.closeCompose()}
            ondiscard={() => store.discardCompose()}
            onpopout={() => void popOutCompose()}
          />
        {:else}
          <ReadingPane {store} bind:this={reading} onpopout={() => void popOutMessage()} />
        {/if}
      </div>
    </div>
  {/if}
  <!-- Short notices (a copied address) float over the whole page, so no column moves. -->
  {#if flash}<p class="flash" role="status">{flash}</p>{/if}
</section>

<style>
  /* Printing one message (T-709, lib/print.ts): only its copy reaches paper. */
  :global([data-mail-print]) {
    display: none;

    /* Ink on white paper whatever the theme (T-767): the copy's own styles
       read these tokens, so a dark theme's light text does not print grey.
       Even the faintest text (the header labels) stays near black: a mid
       grey comes out light on paper. */
    --color-text: var(--gray-950);
    --color-label-secondary: var(--gray-800);
    --color-muted: var(--gray-750);
    --color-faint: var(--gray-700);
    --color-border: var(--gray-300);
    --color-surface: var(--gray-0);
    --color-raised: var(--gray-0);
    --color-fill: transparent;
    --color-field: transparent;

    color-scheme: light;
    color: var(--color-text);
    background: var(--gray-0);
  }

  @media print {
    :global(html[data-mail-printing] body > :not([data-mail-print])) {
      display: none;
    }

    :global(html[data-mail-printing]),
    :global(html[data-mail-printing] body) {
      overflow: visible;
      block-size: auto;
      color-scheme: light;
      background: Canvas;
    }

    :global(html[data-mail-printing] [data-mail-print]) {
      display: block;

      /* The page has no margin while a message prints (lib/print.ts), so the
         browser draws no header or footer; this padding is the margin, on
         every page. */
      padding: 14mm 16mm;
      box-decoration-break: clone;
    }

    :global([data-mail-print] .pane) {
      overflow: visible;
      block-size: auto;
    }
  }

  .page {
    position: relative;
    display: flex;
    flex-direction: column;

    /* The shell has no gap at the bottom here; the panels end 8px above the
       window's edge, like Tasks and Notes. */
    block-size: calc(100% - 8px);
    min-block-size: 0;
    color: var(--color-text);
    container-type: inline-size;
  }

  .center {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 12px;
    flex: 1;
    margin: 0;
    border-radius: var(--content-radius);
    background: var(--color-page);
    color: var(--color-muted);
    font-size: var(--text-body);
  }

  .scroll {
    flex: 1;
    min-block-size: 0;
    overflow-y: auto;
    border-radius: var(--content-radius);
    background: var(--color-page);
  }

  /* Folders are one plain panel; the list and the message share the other, as
     on Tasks and Notes. The window's colour shows only around them (T-1200). */
  .mail {
    display: grid;
    grid-template-columns: 228px minmax(280px, 380px) minmax(0, 1fr);
    flex: 1;
    min-block-size: 0;
  }

  .side {
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    margin-inline-end: 8px;
    border-radius: var(--content-radius);
    background: var(--color-page);
  }

  /* Folded to a slim icon rail (T-716); the list and reading columns keep their place. */
  .mail:has(.side[data-compact]) {
    grid-template-columns: 60px minmax(280px, 380px) minmax(0, 1fr);
  }

  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 12px 0;
    overflow: auto;
  }

  .rail-rule {
    inline-size: 24px;
    block-size: 1px;
    margin-block: 4px;
    background: var(--color-border);
  }

  .side :global(.tree) {
    flex: 1;
    min-block-size: 0;
    border-end-start-radius: var(--content-radius);
    border-end-end-radius: var(--content-radius);
  }

  /* New message spans the column; the icon tools sit on one row below it. */
  .side-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    padding: 12px 8px 4px;
  }

  .side-head > :global(:last-child) {
    margin-inline-start: auto;
  }

  .compose-button {
    flex: 1 0 100%;
    min-inline-size: 0;
  }

  .compose-button :global(button) {
    inline-size: 100%;
  }

  .listcol {
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    min-inline-size: 0;
    border-start-start-radius: var(--content-radius);
    border-end-start-radius: var(--content-radius);
    background: var(--color-page);
  }

  .listcol :global(.list) {
    flex: 1;
    border-end-start-radius: inherit;
  }

  .listcol :global(.list > .scroll) {
    border-end-start-radius: inherit;
  }

  .list-head {
    display: grid;
    gap: 8px;
    padding: 12px 12px 8px;
    border-inline-end: 1px solid var(--color-border);
  }

  /* The search filter (T-746): the panel floats under the bar, and the
     button keeps its size whatever the count, so nothing moves (DEC-022). */
  .search-box {
    position: relative;
    min-width: 0;
  }

  .search-filter {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    margin-inline-end: -6px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--color-muted);
    cursor: pointer;
    transition:
      color var(--motion-instant) var(--ease-smooth),
      background-color var(--motion-instant) var(--ease-smooth);
  }

  .search-filter:hover,
  .search-filter[aria-expanded="true"] {
    color: var(--color-text);
    background: var(--color-hover);
  }

  .search-filter[aria-pressed="true"] {
    color: var(--color-accent);
  }

  .search-filter:focus-visible {
    outline: none;
    box-shadow: var(--shadow-focus);
  }

  .filter-count {
    position: absolute;
    inset-block-start: 1px;
    inset-inline-end: 1px;
    min-width: 14px;
    height: 14px;
    padding: 0 3px;
    box-sizing: border-box;
    border-radius: var(--radius-capsule);
    background: var(--color-accent);
    color: var(--color-on-accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 14px;
    text-align: center;
    visibility: hidden;
  }

  .filter-count[data-shown] {
    visibility: visible;
  }

  @media (prefers-reduced-motion: reduce) {
    .search-filter {
      transition: none;
    }
  }

  @media (forced-colors: active) {
    .search-filter[aria-pressed="true"] {
      outline: 2px solid Highlight;
    }
  }

  .search-tools {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .search-tools :global([aria-pressed="true"]) {
    background: var(--color-fill-pressed);
  }

  h2 {
    margin: 0;
    font-size: var(--text-page-title);
    font-weight: 600;
  }

  .offline {
    justify-self: start;
    margin: 0;
    padding: 2px 8px;
    border-radius: var(--radius-capsule);
    background: var(--color-fill);
    color: var(--color-muted);
    font-size: var(--text-label);
    font-weight: 500;
  }

  .detail {
    position: relative;
    display: flex;
    flex-direction: column;
    min-block-size: 0;
    min-inline-size: 0;
    border-start-end-radius: var(--content-radius);
    border-end-end-radius: var(--content-radius);
    background: var(--color-page);
  }

  /* Read-only source of one message, over the reading pane (T-363). */
  .source {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    gap: 8px;
    padding: 12px 16px;
    border-radius: inherit;
    background: var(--color-raised);
  }

  /* Filter rules (T-702) reuse the source sheet; the editor scrolls inside it. */
  .rules-sheet {
    grid-template-rows: auto minmax(0, 1fr);
  }

  .rules-body {
    min-block-size: 0;
    overflow: auto;
  }

  .source-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .source-head h3 {
    margin: 0;
    font-size: var(--text-body);
    font-weight: 600;
  }

  .source-state,
  .banner {
    margin: 0;
    padding: 6px 12px;
    background: var(--color-fill);
    color: var(--color-muted);
    font-size: var(--text-label);
  }

  .source .source-text {
    min-block-size: 0;
    margin: 0;
    padding: 8px;
    overflow: auto;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control-compact);
    font-family: var(--font-mono);
    font-size: var(--text-label);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .flash {
    position: absolute;
    inset-block-end: 12px;
    inset-inline: 0;
    z-index: 2;
    width: max-content;
    margin: 0 auto;
    padding: 6px 12px;
    border-radius: var(--radius-capsule);
    background: var(--color-raised);
    color: var(--color-text);
    font-size: var(--text-label);
    box-shadow: var(--shadow-popover);
    pointer-events: none;
  }

  .detail > :global(:last-child),
  .detail > :global(.pane) {
    flex: 1 1 auto;
    min-block-size: 0;
    border-end-end-radius: inherit;
  }

  .bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px;
    padding: 8px 12px;
    border-block-end: 1px solid var(--color-border);
  }

  .gap {
    flex: 1;
  }

  .bar :global(.back) {
    display: none;
  }

  .move-tip {
    display: contents;
  }

  .reply {
    display: inline-flex;
    flex: none;
  }

  .bar :global(.mail-move) {
    display: inline-grid;
    place-items: center;
    inline-size: 28px;
    block-size: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-control-compact);
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .ask-slot {
    display: inline-grid;
    flex: none;
    place-items: center;
    inline-size: 28px;
    block-size: 28px;
  }

  .bar :global(.mail-move:hover) {
    background: var(--color-fill-hover);
  }

  .bar :global(.mail-move:focus-visible) {
    outline: 2px solid var(--color-ring);
  }

  .notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 16px;
    border-block-end: 1px solid var(--color-border);
    background: var(--color-fill);
    color: var(--color-danger);
    font-size: var(--text-label);
  }

  .confirm {
    display: grid;
    gap: 10px;
    padding: 10px 16px;
    border-block-end: 1px solid var(--color-border);
    background: var(--color-raised);
  }

  .confirm p {
    margin: 0;
    font-weight: 550;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  @container (max-width: 900px) {
    .mail {
      grid-template-columns: 188px minmax(0, 1fr);
    }

    .mail:has(.side[data-compact]) {
      grid-template-columns: 60px minmax(0, 1fr);
    }

    .listcol,
    .detail {
      border-radius: var(--content-radius);
    }

    .mail[data-detail="true"] .listcol,
    .mail[data-detail="false"] .detail {
      display: none;
    }

    .mail[data-detail="true"] .side {
      display: none;
    }

    .mail[data-detail="true"] {
      grid-template-columns: minmax(0, 1fr);
    }

    .bar :global(.back) {
      display: inline-flex;
    }
  }
</style>
