import { SvelteMap, SvelteSet } from "svelte/reactivity";
import { commands } from "$shared/ipc/bindings";
import type {
  MailAccountUpdateV1,
  MailAccountV1,
  MailAttachmentPreviewV1,
  MailBodyV1,
  MailChanged,
  MailDeleteImpactV1,
  MailErrorV1,
  MailFlagV1,
  MailFolderRoleV1,
  MailFolderV1,
  MailMessageV1,
  MailPageV1,
  MailSavedSearchV1,
  MailScheduledV1,
  MailSnoozedV1,
  MailSearchFilterV1,
  MailSourceV1,
  MailtoV1,
  MailWindowComposeV1,
} from "$shared/ipc/bindings";
import { events } from "$shared/ipc/native-events";
import { preferences } from "$domain/preferences";
import {
  callMail,
  IMAGES_TIMEOUT,
  READ_TIMEOUT,
  WRITE_TIMEOUT,
  type MailFailure,
  type MailOutcome,
} from "./call";
import { onMailList } from "./rules.svelte";
import {
  composeFor,
  draftCompose,
  signatureText,
  withSignature,
  type ComposeMode,
} from "./compose";
import { ComposeSession } from "./compose.svelte";
import {
  LIST_CONCURRENCY,
  mapBounded,
  mapBoundedByKey,
  retryBusy,
  SEARCH_TIMEOUT,
} from "./fan-out";
import { mergeHits, type SearchProgress } from "./search-hits";
import { rowKey, ThreadIndex, type MailRow, type MailThread } from "./thread";
import { formatAddresses } from "./address";
import {
  combinedQuery,
  emptySearchFilter,
  type MailSearchFilter,
  type MailSearchScope,
} from "./search-filter";

const PAGE_SIZE = 50;
/** Background reads start this long after a folder list arrives (T-397). */
const PREFETCH_DELAY_MS = 2_000;
/** A folder is not read again in the background within this window. */
const PREFETCH_GAP_MS = 60_000;
const PREFETCH_KEYS = 64;
/** The combined view over every account's inbox. */
export const ALL_INBOXES = "*";
/** Folders per account one search everywhere reads (T-700). */
const SEARCH_ALL_FOLDERS = 12;
/** Conversation bodies kept for the reading pane's cards (T-707). */
const PEEKED_BODIES = 20;

type Load = "idle" | "loading" | "ready" | "failed";

type MailSelection = { account: string; folder: string };

/** The remote images of the open message: fetched by the backend on request. */
type RemoteImages = {
  state: Load;
  /** Address as the message wrote it → `data:` URL. */
  images: Readonly<Record<string, string>>;
  error: MailFailure | null;
};

type OpenMessage = {
  row: MailRow;
  state: Load;
  body: MailBodyV1 | null;
  error: MailFailure | null;
  remote: RemoteImages;
};

/** At most this many images are requested per message (the backend's bound). */
const MAX_REMOTE_IMAGES = 24;

const noRemote = (): RemoteImages => ({ state: "idle", images: {}, error: null });

/** An action that could not be completed, shown until dismissed. */
type MailNotice = {
  action:
    | "flag"
    | "move"
    | "copy"
    | "folder"
    | "delete"
    | "archive"
    | "junk"
    | "sync"
    | "open"
    | "account"
    | "order"
    | "search"
    | "scheduled"
    | "snooze";
  error: MailFailure | "no_folder" | "cross_account";
};

const ROLE_ORDER: Record<MailFolderRoleV1, number> = {
  inbox: 0,
  drafts: 1,
  sent: 2,
  archive: 3,
  junk: 4,
  trash: 5,
  other: 6,
};

/** Special-use folders first, in a fixed order, then the rest by name. */
function orderFolders(folders: readonly MailFolderV1[]): MailFolderV1[] {
  return folders
    .filter((folder) => folder.selectable)
    .toSorted(
      (a, b) =>
        ROLE_ORDER[a.role] - ROLE_ORDER[b.role] ||
        a.name.localeCompare(b.name, undefined, { sensitivity: "base" }),
    );
}

/** Failures that mean the server could not be reached, not that it said no. */
const UNREACHABLE: readonly MailFailure[] = ["offline", "timeout", "tls", "unavailable"];
const unreachable = (error: MailFailure | null) => error !== null && UNREACHABLE.includes(error);
/**
 * The same for a server search (T-777): a slow server's search ("timeout") or
 * a stopped one ("busy") is a partial result, never offline.
 */
const searchUnreachable = (error: MailFailure | null) => error !== "timeout" && unreachable(error);

const rowDate = (row: MailRow) => row.message.date ?? 0;
const byNewest = (a: MailRow, b: MailRow) =>
  rowDate(b) - rowDate(a) || b.message.uid - a.message.uid;

/**
 * A folder whose counts are not fresh shows none: the saved figures wait for
 * the background read, and the counts event brings the real ones (T-497).
 */
const shownCounts = (folder: MailFolderV1): MailFolderV1 =>
  folder.counts_known ? folder : { ...folder, unread: 0, total: 0 };

const cacheClearedListeners = new SvelteSet<(store: MailStore) => void>();

/**
 * Runs `listener` with the store that cleared the stored mail, after Rust
 * confirmed it. Lets the kept-store guard drop every other store's rows.
 */
export function onMailCacheCleared(listener: (store: MailStore) => void): () => void {
  cacheClearedListeners.add(listener);
  return () => cacheClearedListeners.delete(listener);
}

/**
 * Mail as the frame sees it. Rust owns accounts, the cache and every server
 * effect; this mirrors what it last said and records what is in flight.
 * Nothing is shown as done before the native reply says so.
 */
/** The quick filters over the message list (DEC-056). */
export type MailListFilter = MailSearchFilterV1;
/** Saved searches kept (the desktop's bound). */
const MAX_SAVED_SEARCHES = 30;
/** Characters of a saved search's name (the desktop's bound). */
export const MAX_SEARCH_NAME = 60;

export class MailStore {
  accounts = $state.raw<readonly MailAccountV1[]>([]);
  accountsState = $state<Load>("idle");
  folders = $state.raw<Readonly<Record<string, readonly MailFolderV1[]>>>({});
  /** Accounts whose folder list could not be read. */
  folderFailures = $state.raw<readonly string[]>([]);
  selection = $state<MailSelection>({ account: ALL_INBOXES, folder: "INBOX" });
  view = $state<"mail" | "settings" | "add">("mail");
  searchText = $state("");
  /** A search reads every folder of every account, not only the open one (T-700). */
  searchAll = $state(false);
  /** What the filter beside the search bar narrows a search to (T-746). */
  searchFilter = $state<MailSearchFilter>(emptySearchFilter());
  /** A search in one account's folders, not every account's (T-746). */
  searchAccount = $state<string | null>(null);
  /** The quick filter over the list (DEC-056); a saved search sets its own. */
  listFilter = $state<MailListFilter>("all");
  /** Searches saved as sidebar folders (T-701), in the person's order. */
  savedSearches = $state.raw<readonly MailSavedSearchV1[]>([]);
  /** The saved search the list shows, by id; null for a folder or a typed search. */
  savedSearch = $state<string | null>(null);
  /** Messages waiting to be sent later (T-706), soonest first. */
  scheduled = $state.raw<readonly MailScheduledV1[]>([]);
  /** The list column shows the scheduled messages instead of a folder. */
  showScheduled = $state(false);
  /** Messages snoozed until a time (T-711), soonest first. */
  snoozed = $state.raw<readonly MailSnoozedV1[]>([]);
  listScroll = $state(0);
  query = $state("");
  /** The words last searched for, without the filter panel's (T-746). */
  private typedQuery = "";
  rows = $state.raw<readonly MailRow[]>([]);
  listState = $state<Load>("idle");
  listError = $state<MailFailure | null>(null);
  /** The list is the local cache because the server could not be reached. */
  fromCache = $state(false);
  /** The last request that needed the server could not reach it. */
  private cut = $state(false);
  /**
   * Mail is showing what is saved on this computer: the list came from the
   * cache, or the last server request found no connection. Reading what is
   * cached still works; anything that needs the server says why it failed.
   */
  offline = $derived(this.fromCache || this.cut);
  loadingMore = $state(false);
  refreshing = $state(false);
  /**
   * The server search still running (T-777): folders answered of all it
   * reads. Null once the last folder answered or the search was left.
   */
  searchProgress = $state.raw<SearchProgress | null>(null);
  syncing = $state(false);
  open = $state<OpenMessage | null>(null);
  compose = $state<ComposeSession | null>(null);
  notice = $state<MailNotice | null>(null);
  /**
   * Messages the person asked to delete in an account that has no Trash
   * folder. Nothing was removed; they wait for an explicit yes before the
   * delete is sent again as a permanent one.
   */
  permanentDelete = $state.raw<readonly MailRow[] | null>(null);
  /** A clicked `mailto:` link waiting while an unsent message is open. */
  pendingLink = $state.raw<MailtoV1 | null>(null);
  /** Rows with an action in flight; they render as pending, unchanged. */
  pending = $state.raw<readonly string[]>([]);
  /**
   * The conversations chosen in the list, by thread key (T-358). A key whose
   * conversation left the list chooses nothing.
   */
  readonly selected = new SvelteSet<string>();
  /** Where a Shift range starts: the last conversation chosen on its own. */
  anchor = $state<string | null>(null);

  /** `next_before` per `account/folder` source; null means the end was reached. */
  private cursors = $state.raw<Readonly<Record<string, number | null>>>({});

  /** Search is active for the current list. */
  searching = $derived(this.query.trim().length > 0);
  /** Threads of the rows, grown a page at a time rather than rebuilt (T-411). */
  private threadIndex = new ThreadIndex();
  /**
   * A search keeps its conversations in the order they arrived, so the hits
   * of each folder go below those shown and nothing moves (T-777, DEC-022).
   */
  threads = $derived(this.threadIndex.sync(this.rows, this.searching ? "arrival" : "newest"));
  /** Unread in every inbox: the figure for a badge. */
  unread = $derived(
    Object.values(this.folders)
      .flatMap((list) => list.filter((folder) => folder.role === "inbox"))
      .reduce((sum, folder) => sum + (folder.counts_known ? folder.unread : 0), 0),
  );
  hasMore = $derived(Object.values(this.cursors).some((cursor) => cursor !== null));
  /** Clicks on a new-mail toast seen by this store. */
  inboxRequests = $state(0);

  private stop: (() => void) | null = null;
  private active = false;
  private generation = 0;
  private listSequence = 0;
  private openSequence = 0;
  private refreshQueued = false;
  private lifetime = new AbortController();
  /** When each folder was last read in the background, by `account/folder`. */
  private prefetched = new SvelteMap<string, number>();
  /** Accounts whose Inbox and Sent wait to be read in the background. */
  private prefetchQueue = new SvelteSet<string>();
  private prefetchTimer: ReturnType<typeof setTimeout> | null = null;
  private prefetchRunning = false;
  /** List reads in flight; a background read waits while this is above zero. */
  private listReads = 0;
  /** The folder the desktop watches for new mail as the open one (T-409). */
  private watched: { account: string; folder: string | null } | null = null;
  /** Accounts the running server search of this store reads (T-777); null when none runs. */
  private serverSearch: ReadonlySet<string> | null = null;

  /** Subscribes before the first read so a change in between is not lost. */
  async start() {
    if (this.active) {
      await this.refreshQuietly();
      return;
    }
    this.active = true;
    const generation = ++this.generation;
    this.lifetime = new AbortController();
    const stop = await events.mailChanged.listen((event) => this.changed(event.payload));
    const stopInbox = await events.mailShowInbox.listen(() => this.showInbox());
    if (!this.active || generation !== this.generation) {
      stop();
      stopInbox();
      return;
    }
    const stopLists = onMailList("searches", () => void this.reloadSavedSearches());
    this.stop = () => {
      stop();
      stopInbox();
      stopLists();
    };
    await this.loadAccounts();
    void this.loadSavedSearches();
    void this.loadScheduled();
    void this.loadSnoozed();
  }

  /** A new-mail toast was clicked: return to the combined inbox. */
  showInbox() {
    this.inboxRequests++;
    if (this.accountsState !== "ready" || this.accounts.length === 0) return;
    void this.select(ALL_INBOXES, "INBOX");
  }

  dispose() {
    this.stopServerSearch();
    this.watchOpenFolder(null, null);
    this.threadIndex.reset();
    this.active = false;
    this.generation++;
    this.stop?.();
    this.stop = null;
    this.lifetime.abort();
    this.lifetime = new AbortController();
    this.permanentDelete = null;
    this.pendingLink = null;
    if (this.prefetchTimer !== null) clearTimeout(this.prefetchTimer);
    this.prefetchTimer = null;
    this.prefetchQueue.clear();
    this.prefetched.clear();
    this.forgetMessages();
    this.notice = null;
    this.accounts = [];
    this.folders = {};
    this.folderFailures = [];
    this.accountsState = "idle";
  }

  /**
   * Drops everything read from the stored mail (list, open message, search,
   * selection, draft) while the accounts and folders stay.
   */
  private forgetMessages() {
    this.peeked.clear();
    this.compose?.dispose();
    this.compose = null;
    this.permanentDelete = null;
    this.pendingLink = null;
    this.rows = [];
    this.open = null;
    this.cursors = {};
    this.selected.clear();
    this.anchor = null;
    this.query = "";
    this.searchText = "";
    this.savedSearch = null;
    this.listFilter = "all";
    this.showScheduled = false;
    this.scheduled = [];
    this.snoozed = [];
    this.listState = "idle";
    this.listError = null;
    this.pending = [];
  }

  account(id: string) {
    return this.accounts.find((account) => account.id === id);
  }

  foldersOf(id: string): readonly MailFolderV1[] {
    return orderFolders(this.folders[id] ?? []).map(shownCounts);
  }

  inboxOf(id: string) {
    return (this.folders[id] ?? []).find((folder) => folder.role === "inbox");
  }

  roleFolder(id: string, role: MailFolderRoleV1) {
    return (this.folders[id] ?? []).find((folder) => folder.role === role);
  }

  // Accounts and folders ------------------------------------------------------

  async loadAccounts() {
    const generation = this.generation;
    if (this.accountsState !== "ready") this.accountsState = "loading";
    const outcome = await callMail(
      () => commands.mailAccounts(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation || outcome.ok === "aborted") return;
    if (!outcome.ok) {
      this.accountsState = this.accountsState === "ready" ? "ready" : "failed";
      return;
    }
    this.accounts = outcome.value;
    this.accountsState = "ready";
    const known = outcome.value.map((account) => account.id);
    const kept = Object.entries(this.folders).filter(([id]) => known.includes(id));
    this.folders = Object.fromEntries(kept);
    if (this.selection.account !== ALL_INBOXES && !known.includes(this.selection.account)) {
      this.selection = { account: ALL_INBOXES, folder: "INBOX" };
      this.syncWatch();
    }
    await Promise.all(outcome.value.map((account) => this.loadFolders(account.id)));
    if (generation === this.generation && outcome.value.length) await this.loadList();
    else if (!outcome.value.length) this.rows = [];
  }

  async loadFolders(account: string, fresh = false) {
    const generation = this.generation;
    const outcome = await callMail(
      () => (fresh ? commands.mailSync(account) : commands.mailFolders(account)),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation || outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      if (!this.folderFailures.includes(account))
        this.folderFailures = [...this.folderFailures, account];
      if (unreachable(outcome.error)) this.cut = true;
      return false;
    }
    if (fresh) this.cut = false;
    this.folderFailures = this.folderFailures.filter((id) => id !== account);
    this.folders = { ...this.folders, [account]: outcome.value };
    this.queuePrefetch(account);
    return true;
  }

  /**
   * Reads the account's Inbox and Sent in the background once its folders have
   * arrived, so opening them is served from the cache (T-397). Repeated folder
   * reads inside the delay share one run.
   */
  private queuePrefetch(account: string) {
    this.prefetchQueue.add(account);
    if (this.prefetchTimer !== null) return;
    this.prefetchTimer = setTimeout(() => {
      this.prefetchTimer = null;
      void this.runPrefetch();
    }, PREFETCH_DELAY_MS);
  }

  /** Works through the queue one folder at a time; stops when the store is disposed. */
  private async runPrefetch() {
    if (this.prefetchRunning) return;
    this.prefetchRunning = true;
    const generation = this.generation;
    try {
      while (this.active && generation === this.generation) {
        const account = this.prefetchQueue.values().next().value;
        if (account === undefined) break;
        this.prefetchQueue.delete(account);
        for (const role of ["inbox", "sent"] as const) {
          const folder = this.roleFolder(account, role);
          if (!folder) continue;
          await this.prefetch(account, folder.path);
          if (!this.active || generation !== this.generation) return;
        }
      }
    } finally {
      this.prefetchRunning = false;
    }
  }

  /**
   * Reads a folder's first page so the cache holds it before the person opens
   * it (T-397). The backend stores the answer, so it is dropped here. Skipped
   * while a list load is pending, for a folder on screen, and for a folder read
   * within the last minute. It never changes the list or the failure state.
   */
  async prefetch(account: string, folder: string): Promise<void> {
    if (this.listReads > 0) return;
    const onScreen = this.sources().some(
      (source) => source.account === account && source.folder === folder,
    );
    if (onScreen) return;
    const key = `${account}/${folder}`;
    const now = Date.now();
    const last = this.prefetched.get(key);
    if (last !== undefined && now - last < PREFETCH_GAP_MS) return;
    this.prefetched.delete(key);
    this.prefetched.set(key, now);
    if (this.prefetched.size > PREFETCH_KEYS) {
      const oldest = this.prefetched.keys().next().value;
      if (oldest !== undefined) this.prefetched.delete(oldest);
    }
    try {
      await callMail(
        () => commands.mailMessages(account, folder, { before_uid: null, limit: PAGE_SIZE }),
        READ_TIMEOUT,
        this.lifetime.signal,
      );
    } catch {
      // Best effort: a background read that fails changes nothing the person sees.
    }
  }

  /** Refreshes folders and the current list in the background without switching to 'loading'. */
  async refreshQuietly() {
    if (!this.active || !this.accounts.length) return;
    const generation = this.generation;
    await Promise.all(this.accounts.map((account) => this.loadFolders(account.id)));
    if (generation === this.generation && this.accounts.length) {
      await this.loadList(true);
    }
  }

  /** Asks the servers for fresh folders and counts; the cache is shown meanwhile. */
  async sync() {
    if (this.syncing) return;
    this.syncing = true;
    const generation = this.generation;
    const results = await Promise.all(
      this.accounts.map((account) => this.loadFolders(account.id, true)),
    );
    if (generation !== this.generation) return;
    this.syncing = false;
    if (results.some((ok) => !ok)) this.notice = { action: "sync", error: "unavailable" };
    await this.loadList();
  }

  // Selection and list --------------------------------------------------------

  /** The `account/folder` pairs the current selection reads. */
  private sources(): { account: string; folder: string }[] {
    if (this.searchAll && (this.query.trim() || this.savedSearch)) return this.everyFolder();
    if (this.selection.account === ALL_INBOXES) {
      return this.accounts.flatMap((account) => {
        const inbox = this.inboxOf(account.id);
        return [{ account: account.id, folder: inbox?.path ?? "INBOX" }];
      });
    }
    return [{ account: this.selection.account, folder: this.selection.folder }];
  }

  /**
   * Every selectable folder of every account for a search everywhere (T-700),
   * the role folders first, at most {@link SEARCH_ALL_FOLDERS} per account so
   * one search stays a bounded number of server commands.
   */
  private everyFolder(): { account: string; folder: string }[] {
    const rank = (role: string) =>
      ["inbox", "sent", "archive", "drafts", "other", "junk", "trash"].indexOf(role);
    const searchAccount = this.searchAccount;
    const accounts = searchAccount
      ? this.accounts.filter((account) => account.id === searchAccount)
      : this.accounts;
    return accounts.flatMap((account) =>
      (this.folders[account.id] ?? [])
        .filter((folder) => folder.selectable)
        .toSorted((a, b) => rank(a.role) - rank(b.role))
        .slice(0, SEARCH_ALL_FOLDERS)
        .map((folder) => ({ account: account.id, folder: folder.path })),
    );
  }

  /** Switches a search between the open folder and everything; a running search reads again. */
  setSearchAll(on: boolean) {
    if (this.searchAll === on) return;
    this.searchAll = on;
    if (!on) this.searchAccount = null;
    if (this.searching) void this.search(this.typedQuery);
  }

  /** Where a search looks (T-746): the open folder, the open account or everywhere. */
  searchScope(): MailSearchScope {
    if (!this.searchAll) return "folder";
    return this.searchAccount ? "account" : "all";
  }

  /**
   * Narrows the search by the filter panel (T-746) and runs it again with
   * the typed words. "This account" is the open account's folders; in the
   * combined inboxes it is every account.
   */
  applySearchFilter(filter: MailSearchFilter, scope: MailSearchScope) {
    this.searchFilter = { ...filter };
    const account = this.selection.account === ALL_INBOXES ? null : this.selection.account;
    this.searchAll = scope !== "folder";
    this.searchAccount = scope === "account" ? account : null;
    return this.search(this.searchText);
  }

  /** Clears the filter panel's choices and runs the search again (T-746). */
  clearSearchFilter() {
    this.searchFilter = emptySearchFilter();
    this.searchAll = false;
    this.searchAccount = null;
    return this.search(this.searchText);
  }

  select(account: string, folder: string) {
    this.threadIndex.reset();
    // Leaving a saved search leaves its filter too.
    if (this.savedSearch) this.listFilter = "all";
    this.savedSearch = null;
    this.showScheduled = false;
    this.selection = { account, folder };
    this.syncWatch();
    this.query = "";
    // Choosing a folder means the next search is that folder's again.
    this.searchAll = false;
    this.searchAccount = null;
    this.searchFilter = emptySearchFilter();
    this.open = null;
    this.clearSelection();
    this.notice = null;
    return this.loadList();
  }

  /**
   * Tells the desktop which folder is open, so its new mail arrives without a
   * refresh (T-409). The Inbox and the combined view send null: the Inbox has
   * its own watch (T-408), and the combined view watches nothing.
   */
  private syncWatch() {
    const { account, folder } = this.selection;
    if (account === ALL_INBOXES) {
      this.watchOpenFolder(null, null);
      return;
    }
    const inbox = this.inboxOf(account)?.path ?? "INBOX";
    this.watchOpenFolder(account, folder === inbox ? null : folder);
  }

  /** The desktop keeps one extra folder per account: a change clears the old account. */
  private watchOpenFolder(account: string | null, folder: string | null) {
    const previous = this.watched;
    const next = account === null ? null : { account, folder };
    if (previous?.account === next?.account && previous?.folder === next?.folder) return;
    this.watched = next;
    if (previous && previous.account !== next?.account) this.sendWatch(previous.account, null);
    if (next) this.sendWatch(next.account, next.folder);
  }

  /**
   * Tells the desktop to stop the server search this store left or replaced
   * (T-777): its running and waiting folders end and the search connection
   * is released. Fire and forget, never tied to the store's lifetime signal,
   * so it also goes out while the store is disposed.
   */
  private stopServerSearch() {
    const accounts = this.serverSearch;
    this.serverSearch = null;
    this.searchProgress = null;
    if (!accounts) return;
    for (const account of accounts) {
      void callMail(() => commands.mailSearchStop(account), READ_TIMEOUT);
    }
  }

  /** Fire and forget: a refusal (a private window, Mail off) leaves the list as it is. */
  private sendWatch(account: string, folder: string | null) {
    void callMail(() => commands.mailWatchFolder(account, folder), READ_TIMEOUT);
  }

  /** A folder's title and whether it is the combined inbox, for the header. */
  get current(): { combined: boolean; folder: MailFolderV1 | null } {
    if (this.selection.account === ALL_INBOXES) return { combined: true, folder: null };
    const folder = (this.folders[this.selection.account] ?? []).find(
      (candidate) => candidate.path === this.selection.folder,
    );
    return { combined: false, folder: folder ? shownCounts(folder) : null };
  }

  /** Reads the first page (or the search) of every source. */
  async loadList(quiet = false) {
    this.listReads++;
    try {
      await this.readList(quiet);
    } finally {
      this.listReads--;
    }
  }

  private async readList(quiet: boolean) {
    const sequence = ++this.listSequence;
    // A new list replaces a server search still running (T-777). The stop goes
    // out before this list's own search: that one asks the saved mail first.
    this.stopServerSearch();
    const generation = this.generation;
    const sources = this.sources();
    const query = this.query.trim();
    if (!sources.length) {
      this.rows = [];
      this.listState = "ready";
      this.refreshing = false;
      return;
    }
    let hasCachedRows = false;
    // A search shows the saved hits first, at once; the server answer then replaces
    // each account's hits (T-415). Keyed by `account/folder`.
    const localHits = new SvelteMap<string, MailRow[]>();
    // Every fan-out below stays within the desktop's admission bound (T-760),
    // and a read still waiting its turn is not sent once a newer list started.
    const stale = () => generation !== this.generation || sequence !== this.listSequence;
    const read = <T>(
      request: () => Promise<{ status: "ok"; data: T } | { status: "error"; error: MailErrorV1 }>,
      timeout = READ_TIMEOUT,
    ): Promise<MailOutcome<T> | { ok: "aborted" }> =>
      retryBusy<T>(
        () =>
          stale()
            ? Promise.resolve({ ok: "aborted" as const })
            : callMail(request, timeout, this.lifetime.signal),
        this.lifetime.signal,
      );
    if (query) {
      const hits = await mapBounded(sources, LIST_CONCURRENCY, async (source) => ({
        source,
        outcome: await read(() => commands.mailSearchCached(source.account, source.folder, query)),
      }));
      if (generation !== this.generation || sequence !== this.listSequence) return;
      for (const { source, outcome } of hits) {
        if (outcome.ok === "aborted") return;
        if (!outcome.ok || !outcome.value.messages.length) continue;
        const key = `${source.account}/${source.folder}`;
        localHits.set(
          key,
          outcome.value.messages.map((message) => this.rowOf(source, message)),
        );
      }
      const saved = [...localHits.values()].flat();
      if (saved.length > 0) {
        hasCachedRows = true;
        this.rows = saved.toSorted(byNewest);
        this.listState = "ready";
        this.listError = null;
        this.refreshing = true;
      }
    }
    let cachedCmd: typeof commands.mailCachedMessages | null = null;
    if (!query) {
      try {
        cachedCmd = commands.mailCachedMessages;
      } catch {
        cachedCmd = null;
      }
    }
    if (cachedCmd) {
      const readCached = cachedCmd;
      const cachedResults = await mapBounded(sources, LIST_CONCURRENCY, async (source) => {
        const outcome = await read(() =>
          readCached(source.account, source.folder, {
            before_uid: null,
            limit: PAGE_SIZE,
          }),
        );
        return { source, outcome };
      });
      if (generation !== this.generation || sequence !== this.listSequence) return;
      const cachedRows: MailRow[] = [];
      const cachedCursors: Record<string, number | null> = {};
      for (const { source, outcome } of cachedResults) {
        if (outcome.ok === "aborted") return;
        if (!outcome.ok || !outcome.value.messages.length) continue;
        cachedCursors[`${source.account}/${source.folder}`] = outcome.value.next_before;
        for (const message of outcome.value.messages) {
          cachedRows.push(this.rowOf(source, message));
        }
      }
      if (cachedRows.length > 0) {
        hasCachedRows = true;
        this.rows = cachedRows.toSorted(byNewest);
        this.cursors = cachedCursors;
        this.listState = "ready";
        this.listError = null;
        this.refreshing = true;
      }
    }
    if (!hasCachedRows && !quiet) {
      this.listState = this.rows.length ? this.listState : "loading";
      if (this.listState !== "ready") this.listState = "loading";
    }
    type Read = {
      source: { account: string; folder: string };
      outcome: MailOutcome<MailMessageV1[] | MailPageV1> | { ok: "aborted" };
      page: true | null;
    };
    let results: Read[];
    // A search the person started shows each folder's hits as they arrive
    // (T-777); a quiet rerun swaps the whole list once, as before.
    const folderByFolder = query.length > 0 && !quiet;
    if (query) {
      // A server search reads one folder at a time per account, on that
      // account's own search connection, and waits for a slow server
      // (T-777). Until it ends, a newer list stops it.
      const searching: ReadonlySet<string> = new SvelteSet(sources.map((s) => s.account));
      this.serverSearch = searching;
      if (folderByFolder) {
        this.searchProgress = { done: 0, total: sources.length };
        // The rows of the list before the search never mix with its hits.
        if (!hasCachedRows) {
          this.rows = [];
          this.listState = "loading";
        }
      }
      const current = () => !stale() && this.serverSearch === searching;
      results = await mapBoundedByKey(
        sources,
        LIST_CONCURRENCY,
        (source) => source.account,
        async (source): Promise<Read> => {
          const outcome = await read(
            () => commands.mailSearch(source.account, source.folder, query),
            SEARCH_TIMEOUT,
          );
          // A search that was left or replaced adds nothing more.
          if (folderByFolder && current() && outcome.ok !== "aborted") {
            this.showFolderHits(source, outcome);
          }
          return { source, outcome, page: null };
        },
      );
      if (this.serverSearch === searching) {
        this.serverSearch = null;
        this.searchProgress = null;
      }
    } else {
      results = await mapBounded(sources, LIST_CONCURRENCY, async (source): Promise<Read> => ({
        source,
        outcome: await read(() =>
          commands.mailMessages(source.account, source.folder, {
            before_uid: null,
            limit: PAGE_SIZE,
          }),
        ),
        page: true,
      }));
    }
    // A newer request (a click, an event, a keystroke) outranks this answer.
    if (generation !== this.generation || sequence !== this.listSequence) return;
    // A slow or stopped server search is never "offline" (T-777).
    const offlineBy = query ? searchUnreachable : unreachable;
    this.refreshing = false;
    const rows: MailRow[] = [];
    const cursors: Record<string, number | null> = {};
    let failure: MailFailure | null = null;
    let succeeded = 0;
    let cached = false;
    let live = false;
    for (const { source, outcome, page } of results) {
      if (outcome.ok === "aborted") return;
      const key = `${source.account}/${source.folder}`;
      if (!outcome.ok) {
        failure ??= outcome.error;
        // A search the server could not answer keeps the saved hits of its account.
        // Only an unreachable server makes them "offline" (T-760): a busy or
        // refused source is a partial result, said by `listError`.
        const saved = localHits.get(key) ?? [];
        if (saved.length > 0 && offlineBy(outcome.error)) cached = true;
        rows.push(...saved);
        continue;
      }
      succeeded += 1;
      if (page && "messages" in outcome.value) {
        cursors[key] = outcome.value.next_before;
        cached ||= outcome.value.from_cache;
        live ||= !outcome.value.from_cache;
        for (const message of outcome.value.messages) rows.push(this.rowOf(source, message));
      } else if (Array.isArray(outcome.value)) {
        cursors[key] = null;
        live = true;
        for (const message of outcome.value) rows.push(this.rowOf(source, message));
      }
    }
    if (succeeded === 0 && hasCachedRows) {
      // The saved rows stay; they are "offline" only when the server could
      // not be reached, otherwise the failure is said as it is (T-760).
      const offline = offlineBy(failure);
      this.fromCache = offline;
      if (offline) this.cut = true;
      this.listError = offline ? null : failure;
      this.listState = "ready";
      return;
    }
    this.cursors = cursors;
    this.fromCache = cached;
    if (live) this.cut = false;
    else if (offlineBy(failure)) this.cut = true;
    // Shown folder by folder, the rows are already in place: sorting them
    // now would move them under the reader (DEC-022).
    if (!folderByFolder) this.rows = rows.toSorted(byNewest);
    if (succeeded === 0) {
      this.listState = "failed";
      this.listError = failure;
    } else {
      this.listState = "ready";
      this.listError = failure;
    }
  }

  /**
   * One folder of the running server search answered (T-777): its hits show
   * at once, after the rows already shown, and the progress counts it. A
   * folder that failed keeps its saved hits; the end of the search says why.
   */
  private showFolderHits(
    source: { account: string; folder: string },
    outcome: MailOutcome<MailMessageV1[]>,
  ) {
    const progress = this.searchProgress;
    if (progress) {
      this.searchProgress = {
        done: Math.min(progress.total, progress.done + 1),
        total: progress.total,
      };
    }
    if (!outcome.ok || !outcome.value.length) return;
    const hits = outcome.value.map((message) => this.rowOf(source, message));
    this.rows = mergeHits(this.rows, hits);
    if (this.listState !== "ready") {
      this.listState = "ready";
      this.listError = null;
    }
  }

  private rowOf(source: { account: string; folder: string }, message: MailRow["message"]): MailRow {
    return {
      key: rowKey(source.account, source.folder, message.uid),
      account: source.account,
      folder: source.folder,
      message,
    };
  }

  /** Reads the next page of every source that has one. Search has no paging. */
  async loadMore() {
    if (this.loadingMore || this.searching || !this.hasMore || this.listState !== "ready") return;
    this.loadingMore = true;
    const generation = this.generation;
    const sequence = this.listSequence;
    const next = this.sources().filter(
      (source) => this.cursors[`${source.account}/${source.folder}`] != null,
    );
    const results = await Promise.all(
      next.map(async (source) => ({
        source,
        outcome: await callMail(
          () =>
            commands.mailMessages(source.account, source.folder, {
              before_uid: this.cursors[`${source.account}/${source.folder}`] ?? null,
              limit: PAGE_SIZE,
            }),
          READ_TIMEOUT,
          this.lifetime.signal,
        ),
      })),
    );
    this.loadingMore = false;
    if (generation !== this.generation || sequence !== this.listSequence) return;
    const rows = [...this.rows];
    // One set for the whole call: a long folder is a linear merge, not a scan per row (T-410).
    const seen = new SvelteSet(rows.map((row) => row.key));
    const cursors = { ...this.cursors };
    for (const { source, outcome } of results) {
      if (outcome.ok === "aborted") return;
      if (!outcome.ok) {
        this.listError = outcome.error;
        continue;
      }
      cursors[`${source.account}/${source.folder}`] = outcome.value.next_before;
      for (const message of outcome.value.messages) {
        const row = this.rowOf(source, message);
        if (!seen.has(row.key)) {
          seen.add(row.key);
          rows.push(row);
        }
      }
    }
    this.cursors = cursors;
    this.rows = rows.toSorted(byNewest);
  }

  /** Searches the current folder; an empty query returns to the folder. */
  search(query: string) {
    this.threadIndex.reset();
    this.showScheduled = false;
    // A typed search is the person's own again, not the saved one.
    if (this.savedSearch) {
      this.savedSearch = null;
      this.listFilter = "all";
      if (!query.trim()) this.searchAll = false;
    }
    // The filter panel's words go with the typed ones (T-746).
    this.typedQuery = query;
    this.query = combinedQuery(query, this.searchFilter);
    this.open = null;
    this.clearSelection();
    return this.loadList();
  }

  // Events --------------------------------------------------------------------

  /** Reads again what the event says moved; the event itself carries no content. */
  private changed(event: MailChanged) {
    if (!this.active) return;
    if (event.kind === "accounts") {
      void this.loadAccounts();
      return;
    }
    if (event.kind === "scheduled") {
      // A scheduled message was added, sent, moved or failed; a sent one is in Sent now.
      void this.loadScheduled();
      void this.loadFolders(event.account);
      return;
    }
    void this.loadFolders(event.account);
    // A snoozed message that came back leaves Snoozed and arrives in the Inbox.
    if (event.kind === "removed" && this.snoozed.length) void this.loadSnoozed();
    // A saved search is read again when mail arrives or leaves, so it stays live.
    if (this.savedSearch) {
      if (event.kind === "new_mail" || event.kind === "removed") this.queueRefresh();
      return;
    }
    if (this.searching) return;
    const here =
      this.selection.account === ALL_INBOXES
        ? this.inboxOf(event.account)?.path === event.folder || event.folder === null
        : this.selection.account === event.account &&
          (event.folder === null || event.folder === this.selection.folder);
    if (here && (event.kind === "new_mail" || event.kind === "removed")) this.queueRefresh();
  }

  /** One list refresh at a time; events that arrive meanwhile share the next. */
  private queueRefresh() {
    if (this.refreshQueued) return;
    this.refreshQueued = true;
    queueMicrotask(() => {
      this.refreshQueued = false;
      if (this.active) void this.loadList();
    });
  }

  // Reading -------------------------------------------------------------------

  async openRow(row: MailRow) {
    const sequence = ++this.openSequence;
    const generation = this.generation;
    this.open = { row, state: "loading", body: null, error: null, remote: noRemote() };
    const outcome = await callMail(
      () => commands.mailMessage(row.account, row.folder, row.message.uid),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (
      generation !== this.generation ||
      sequence !== this.openSequence ||
      outcome.ok === "aborted"
    )
      return;
    if (!outcome.ok) {
      this.open = { row, state: "failed", body: null, error: outcome.error, remote: noRemote() };
      if (unreachable(outcome.error)) this.cut = true;
      return;
    }
    this.open = { row, state: "ready", body: outcome.value, error: null, remote: noRemote() };
    // Reading marks the message seen on the server; the row follows the answer.
    if (!row.message.flags.seen) void this.setSeen([row], true);
  }

  close() {
    this.openSequence++;
    this.open = null;
  }

  /**
   * Releases cached message bodies and remote-image payloads when leaving Mail
   * while keeping accounts, folders and the row list intact for instant return
   * (T-943).
   */
  releaseBodies() {
    this.peeked.clear();
    this.close();
  }

  /** Bodies read for the conversation view, newest last (T-707). */
  private peeked = new SvelteMap<string, MailBodyV1>();

  /**
   * Reads one message of a conversation without opening it, for the cards
   * above the open message. The last {@link PEEKED_BODIES} answers are kept.
   */
  async peekBody(row: MailRow): Promise<MailOutcome<MailBodyV1> | { ok: "aborted" }> {
    if (this.open?.row.key === row.key && this.open.body)
      return { ok: true, value: this.open.body };
    const known = this.peeked.get(row.key);
    if (known) return { ok: true, value: known };
    const generation = this.generation;
    const outcome = await callMail(
      () => commands.mailMessage(row.account, row.folder, row.message.uid),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (generation !== this.generation) return { ok: "aborted" };
    if (outcome.ok === true) {
      this.peeked.set(row.key, outcome.value);
      if (this.peeked.size > PEEKED_BODIES) {
        const oldest = this.peeked.keys().next().value;
        if (oldest !== undefined) this.peeked.delete(oldest);
      }
    }
    return outcome;
  }

  /**
   * "Load images": asks the backend to fetch the `https:` images of the open
   * message. They come back as `data:` URLs; nothing remote is loaded here.
   * Returns whether the images arrived (some may still be left out).
   */
  async loadRemoteImages(urls: readonly string[]) {
    const current = this.open;
    if (!current || current.state !== "ready" || current.remote.state === "loading") return false;
    const { row } = current;
    const wanted = urls.filter((url, at) => urls.indexOf(url) === at).slice(0, MAX_REMOTE_IMAGES);
    if (!wanted.length) return false;
    const sequence = this.openSequence;
    const generation = this.generation;
    this.open = { ...current, remote: { ...current.remote, state: "loading", error: null } };
    const outcome = await callMail(
      () => commands.mailFetchRemoteImages(row.account, row.folder, row.message.uid, wanted),
      IMAGES_TIMEOUT,
      this.lifetime.signal,
    );
    // Only the message that asked may receive the answer.
    if (
      generation !== this.generation ||
      sequence !== this.openSequence ||
      outcome.ok === "aborted" ||
      this.open?.row.key !== row.key
    )
      return false;
    if (!outcome.ok) {
      this.open = { ...this.open, remote: { state: "failed", images: {}, error: outcome.error } };
      return false;
    }
    const images = Object.fromEntries(outcome.value.map((image) => [image.url, image.data_url]));
    this.open = { ...this.open, remote: { state: "ready", images, error: null } };
    return true;
  }

  async saveAttachment(row: MailRow, part: number) {
    const outcome = await callMail(
      () => commands.mailAttachment(row.account, row.folder, row.message.uid, part),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return null;
    if (!outcome.ok) {
      this.failedAction("open", outcome.error);
      return null;
    }
    return outcome.value;
  }

  /** Saves several attachments of one message into a folder the person picks. */
  async saveAttachments(row: MailRow, parts: readonly number[]) {
    const outcome = await callMail(
      () => commands.mailSaveAttachments(row.account, row.folder, row.message.uid, [...parts]),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return null;
    if (!outcome.ok) {
      this.failedAction("open", outcome.error);
      return null;
    }
    return outcome.value;
  }

  /** Saves one message as an `.eml` file where the person chooses (T-709). */
  async exportEml(row: MailRow) {
    const outcome = await callMail(
      () => commands.mailExportEml(row.account, row.folder, row.message.uid, row.message.subject),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return null;
    if (!outcome.ok) {
      this.failedAction("open", outcome.error);
      return null;
    }
    return outcome.value;
  }

  /** The bytes of one image or PDF attachment for a preview; nothing is kept. */
  async attachmentPreview(
    row: MailRow,
    part: number,
  ): Promise<MailOutcome<MailAttachmentPreviewV1>> {
    const outcome = await callMail(
      () => commands.mailAttachmentPreview(row.account, row.folder, row.message.uid, part),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return { ok: false, error: "unavailable" };
    if (!outcome.ok && unreachable(outcome.error)) this.cut = true;
    return outcome;
  }

  // Actions -------------------------------------------------------------------

  private markPending(rows: readonly MailRow[], on: boolean) {
    const keys = rows.map((row) => row.key);
    this.pending = on
      ? [...this.pending, ...keys.filter((key) => !this.pending.includes(key))]
      : this.pending.filter((key) => !keys.includes(key));
  }

  /** An action on this row is in flight. */
  isPending(key: string) {
    return this.pending.includes(key);
  }

  /** Groups rows by `account/folder`, since each command addresses one folder. */
  private grouped(rows: readonly MailRow[]) {
    const groups: { account: string; folder: string; rows: MailRow[] }[] = [];
    for (const row of rows) {
      let group = groups.find((g) => g.account === row.account && g.folder === row.folder);
      if (!group) {
        group = { account: row.account, folder: row.folder, rows: [] };
        groups.push(group);
      }
      group.rows.push(row);
    }
    return groups;
  }

  private patchRows(rows: readonly MailRow[], patch: (row: MailRow) => MailRow | null) {
    const keys = rows.map((row) => row.key);
    this.rows = this.rows.flatMap((row) => {
      if (!keys.includes(row.key)) return [row];
      const next = patch(row);
      return next ? [next] : [];
    });
    if (this.open && keys.includes(this.open.row.key)) {
      const next = patch(this.open.row);
      this.open = next ? { ...this.open, row: next } : null;
    }
  }

  /** Sets a flag on the server, then updates the rows the server confirmed. */
  async setFlag(rows: readonly MailRow[], flag: Exclude<MailFlagV1, "deleted">, on: boolean) {
    const action = "flag";
    if (!rows.length) return true;
    this.markPending(rows, true);
    let allOk = true;
    for (const group of this.grouped(rows)) {
      const outcome = await callMail(
        () =>
          commands.mailSetFlags(
            group.account,
            group.folder,
            group.rows.map((r) => r.message.uid),
            flag,
            on,
          ),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      );
      if (outcome.ok === "aborted") return false;
      if (!outcome.ok) {
        allOk = false;
        this.failedAction(action, outcome.error);
        continue;
      }
      const key = flag === "seen" ? "seen" : "flagged";
      this.patchRows(group.rows, (row) => ({
        ...row,
        message: { ...row.message, flags: { ...row.message.flags, [key]: on } },
      }));
    }
    this.markPending(rows, false);
    return allOk;
  }

  setSeen(rows: readonly MailRow[], seen: boolean) {
    return this.setFlag(rows, "seen", seen);
  }

  setFlagged(rows: readonly MailRow[], flagged: boolean) {
    return this.setFlag(rows, "flagged", flagged);
  }

  /** Moves messages; rows leave the list only after the server accepted it. */
  async move(rows: readonly MailRow[], destination: string, action: MailNotice["action"] = "move") {
    if (!rows.length) return true;
    const movable = rows.filter((row) => row.folder !== destination);
    if (!movable.length) return true;
    this.markPending(movable, true);
    let allOk = true;
    for (const group of this.grouped(movable)) {
      const outcome = await callMail(
        () =>
          commands.mailMove(
            group.account,
            group.folder,
            group.rows.map((r) => r.message.uid),
            destination,
          ),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      );
      if (outcome.ok === "aborted") return false;
      if (!outcome.ok) {
        allOk = false;
        this.failedAction(action, outcome.error);
        continue;
      }
      this.patchRows(group.rows, () => null);
    }
    this.markPending(movable, false);
    // Moved (or archived, or marked junk): nothing chosen is left to act on.
    if (allOk) this.clearSelection();
    return allOk;
  }

  /**
   * Copies the rows into a folder of their own account (T-356), one command
   * per source folder. The rows stay where they are; nothing is shown as
   * copied before the server answered. Rows of another account cannot be
   * copied there: that is refused before anything is sent.
   */
  async copy(rows: readonly MailRow[], destination: { account: string; folder: string }) {
    if (!rows.length) return true;
    if (rows.some((row) => row.account !== destination.account)) {
      this.notice = { action: "copy", error: "cross_account" };
      return false;
    }
    const copyable = rows.filter((row) => row.folder !== destination.folder);
    if (!copyable.length) return true;
    this.markPending(copyable, true);
    let allOk = true;
    for (const group of this.grouped(copyable)) {
      const outcome = await callMail(
        () =>
          commands.mailCopy(
            group.account,
            group.folder,
            group.rows.map((r) => r.message.uid),
            destination.folder,
          ),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      );
      if (outcome.ok === "aborted") return false;
      if (!outcome.ok) {
        allOk = false;
        this.failedAction("copy", outcome.error);
      }
    }
    this.markPending(copyable, false);
    return allOk;
  }

  /**
   * A message's raw source for "View source" (T-356): the text, cut by the
   * backend at its bound and marked when it was, or why it could not be read.
   */
  async source(row: MailRow): Promise<MailOutcome<MailSourceV1>> {
    const outcome = await callMail(
      () => commands.mailSource(row.account, row.folder, row.message.uid),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return { ok: false, error: "unavailable" };
    if (!outcome.ok && unreachable(outcome.error)) this.cut = true;
    return outcome;
  }

  // Choosing several conversations (T-358) -----------------------------------

  /** Picks only this conversation; it becomes the anchor of a range. */
  selectOnly(thread: MailThread) {
    this.selected.clear();
    this.selected.add(thread.key);
    this.anchor = thread.key;
  }

  /** Adds or removes one conversation (Ctrl or Cmd click). */
  toggleSelect(thread: MailThread) {
    if (this.selected.has(thread.key)) this.selected.delete(thread.key);
    else this.selected.add(thread.key);
    this.anchor = thread.key;
  }

  /** Picks every conversation from the anchor to this one (Shift click). */
  selectRange(thread: MailThread) {
    const keys = this.threads.map((candidate) => candidate.key);
    const from = this.anchor === null ? -1 : keys.indexOf(this.anchor);
    const to = keys.indexOf(thread.key);
    if (from < 0 || to < 0) {
      this.selectOnly(thread);
      return;
    }
    const [low, high] = from <= to ? [from, to] : [to, from];
    this.selected.clear();
    for (const key of keys.slice(low, high + 1)) this.selected.add(key);
  }

  clearSelection() {
    if (this.selected.size === 0 && this.anchor === null) return;
    this.selected.clear();
    this.anchor = null;
  }

  /** Every message of the chosen conversations still in the list. */
  selectedRows(): MailRow[] {
    return this.threads
      .filter((thread) => this.selected.has(thread.key))
      .flatMap((thread) => thread.rows);
  }

  /**
   * What an action applies to, in this order: (1) more than one conversation
   * chosen: all their rows; (2) a given conversation: its rows; (3) exactly one
   * conversation chosen, even when another is open: its rows; (4) otherwise the
   * open conversation's rows; (5) otherwise the stored draft open in the
   * compose pane, when the list shows it (T-765); or none. A chosen key no
   * longer in the list is ignored.
   */
  actionRows(fallback?: MailThread): MailRow[] {
    const chosen = this.threads.filter((thread) => this.selected.has(thread.key));
    if (chosen.length > 1) return chosen.flatMap((thread) => thread.rows);
    if (fallback) return [...fallback.rows];
    if (chosen.length === 1) return [...chosen[0]!.rows];
    const openKey = this.open?.row.key;
    const open = openKey
      ? this.threads.find((thread) => thread.rows.some((row) => row.key === openKey))
      : undefined;
    return open ? [...open.rows] : this.composeDraftRows();
  }

  /**
   * The list's row of the draft being written in the compose pane: a draft
   * opened from Drafts (T-743) is not open in the reading pane, yet Delete,
   * Move and the other list actions still apply to it (T-765). Its saves
   * replace it under a new number, so it is found by its Message-ID.
   */
  composeDraftRows(): MailRow[] {
    const compose = this.compose;
    const id = compose?.draftMessageId;
    if (!compose || !id) return [];
    return this.rows.filter(
      (row) =>
        row.account === compose.account &&
        row.message.message_id === id &&
        this.isDrafts(row.account, row.folder),
    );
  }

  // Folders (T-357) -----------------------------------------------------------

  /** System folders (any role) can be neither renamed, moved nor deleted. */
  isProtected(folder: MailFolderV1) {
    return folder.role !== "other";
  }

  /** The delimiter of an account's folder, else the account's, else `/`. */
  private delimiterOf(account: string, path: string) {
    const folders = this.folders[account] ?? [];
    return (
      folders.find((folder) => folder.path === path)?.delimiter ??
      folders.find((folder) => folder.delimiter)?.delimiter ??
      "/"
    );
  }

  private parentOf(account: string, path: string): string | null {
    const delimiter = this.delimiterOf(account, path);
    const at = path.lastIndexOf(delimiter);
    return at > 0 ? path.slice(0, at) : null;
  }

  private leafOf(account: string, path: string) {
    const delimiter = this.delimiterOf(account, path);
    return path.slice(path.lastIndexOf(delimiter) + delimiter.length);
  }

  /**
   * Runs one folder command; on success the account's folders are read again
   * and the answer comes back wrapped (a command may answer `null`), else null.
   */
  private async folderCommand<T>(
    account: string,
    run: () => Promise<{ status: "ok"; data: T } | { status: "error"; error: MailErrorV1 }>,
  ): Promise<{ value: T } | null> {
    const outcome = await callMail(run, WRITE_TIMEOUT, this.lifetime.signal);
    if (outcome.ok === "aborted") return null;
    if (!outcome.ok) {
      this.failedAction("folder", outcome.error);
      return null;
    }
    await this.loadFolders(account);
    return { value: outcome.value };
  }

  /** The selection followed a folder from `from` to `to` (a rename or move). */
  private followFolder(account: string, from: string, to: string) {
    if (this.selection.account !== account) return;
    const current = this.selection.folder;
    const delimiter = this.delimiterOf(account, to);
    if (current !== from && !current.startsWith(from + delimiter)) return;
    this.selection = { account, folder: to + current.slice(from.length) };
    this.syncWatch();
    void this.loadList();
  }

  /** Creates a folder under `parent` (or at the top) and returns its path. */
  async createFolder(account: string, parent: string | null, name: string) {
    const created = await this.folderCommand(account, () =>
      commands.mailCreateFolder(account, parent, name),
    );
    return created?.value ?? null;
  }

  /** Renames a folder in place; the selection follows it. Returns the new path. */
  async renameFolder(account: string, path: string, newName: string) {
    const parent = this.parentOf(account, path);
    const renamed = await this.folderCommand(account, () =>
      commands.mailRenameFolder(account, path, parent, newName),
    );
    if (renamed !== null) this.followFolder(account, path, renamed.value);
    return renamed?.value ?? null;
  }

  /** Moves a folder under `newParent` (or to the top), keeping its name. */
  async moveFolder(account: string, path: string, newParent: string | null) {
    const leaf = this.leafOf(account, path);
    const moved = await this.folderCommand(account, () =>
      commands.mailRenameFolder(account, path, newParent, leaf),
    );
    if (moved !== null) this.followFolder(account, path, moved.value);
    return moved?.value ?? null;
  }

  /** What deleting a folder would remove, for the confirmation to name. */
  async deleteImpact(account: string, path: string): Promise<MailOutcome<MailDeleteImpactV1>> {
    const outcome = await callMail(
      () => commands.mailFolderDeleteImpact(account, path),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return { ok: false, error: "unavailable" };
    return outcome;
  }

  /**
   * Deletes a folder (and the folders below it when `withSubfolders`, after
   * the person confirmed the impact). A selected folder inside it gives way
   * to the account's Inbox.
   */
  async deleteFolder(account: string, path: string, withSubfolders = false) {
    const done = await this.folderCommand(account, () =>
      commands.mailDeleteFolder(account, path, withSubfolders),
    );
    if (done === null) return false;
    const delimiter = this.delimiterOf(account, path);
    const current = this.selection.folder;
    if (
      this.selection.account === account &&
      (current === path || current.startsWith(path + delimiter))
    ) {
      await this.select(account, this.inboxOf(account)?.path ?? "INBOX");
    }
    return true;
  }

  /** Marks every message of a folder read; returns how many were marked. */
  async markFolderRead(account: string, path: string) {
    const marked = await this.folderCommand(account, () =>
      commands.mailMarkFolderRead(account, path),
    );
    if (marked !== null && this.showsFolder(account, path)) void this.loadList(true);
    return marked?.value ?? null;
  }

  /**
   * Empties Trash or Junk. `expectedCount` is what the person confirmed; the
   * backend refuses when the folder holds more by then. Returns how many went.
   */
  async emptyFolder(account: string, path: string, expectedCount: number) {
    const removed = await this.folderCommand(account, () =>
      commands.mailEmptyFolder(account, path, expectedCount),
    );
    if (removed !== null && this.showsFolder(account, path)) void this.loadList(true);
    return removed?.value ?? null;
  }

  /** The list shows this folder now (on its own or as an inbox of all inboxes). */
  private showsFolder(account: string, path: string) {
    return this.sources().some((source) => source.account === account && source.folder === path);
  }

  /** Moves to the account's folder with this role, or says there is none. */
  async moveToRole(rows: readonly MailRow[], role: "archive" | "junk") {
    const accounts = rows.map((row) => row.account).filter((id, at, all) => all.indexOf(id) === at);
    for (const id of accounts) {
      if (!this.roleFolder(id, role)) {
        this.notice = { action: role, error: "no_folder" };
        return false;
      }
    }
    let ok = true;
    for (const id of accounts) {
      const target = this.roleFolder(id, role)!;
      ok =
        (await this.move(
          rows.filter((row) => row.account === id),
          target.path,
          role,
        )) && ok;
    }
    return ok;
  }

  /**
   * Into Trash, or for good when the messages are already in Trash. An
   * account with no Trash folder removes nothing and answers `no_trash`;
   * those messages go to {@link permanentDelete} to be confirmed, and only
   * {@link confirmPermanentDelete} sends `permanent`.
   */
  async remove(rows: readonly MailRow[], permanent = false) {
    if (!rows.length) return true;
    this.markPending(rows, true);
    let allOk = true;
    const unconfirmed: MailRow[] = [];
    // The draft being written, when it is among the rows (T-765).
    const draftKeys = this.composeDraftRows().map((row) => row.key);
    const writing = this.compose;
    let draftGone = false;
    for (const group of this.grouped(rows)) {
      const outcome = await callMail(
        () =>
          commands.mailDelete(
            group.account,
            group.folder,
            group.rows.map((r) => r.message.uid),
            permanent,
          ),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      );
      if (outcome.ok === "aborted") return false;
      if (!outcome.ok) {
        allOk = false;
        if (outcome.error === "no_trash" && !permanent) unconfirmed.push(...group.rows);
        else this.failedAction("delete", outcome.error);
        continue;
      }
      draftGone ||= group.rows.some((row) => draftKeys.includes(row.key));
      this.patchRows(group.rows, () => null);
    }
    this.markPending(rows, false);
    if (unconfirmed.length) this.permanentDelete = unconfirmed;
    if (allOk) this.clearSelection();
    // The pane of a deleted draft closes without storing it again (T-765):
    // the server already removed it, so nothing is saved or deleted twice.
    if (draftGone && writing && this.compose === writing) this.releaseCompose();
    return allOk;
  }

  /** The person said yes: delete the waiting messages for good. */
  async confirmPermanentDelete() {
    const rows = this.permanentDelete;
    if (!rows) return false;
    this.permanentDelete = null;
    return this.remove(rows, true);
  }

  /** The person said no: nothing was removed and nothing will be. */
  cancelPermanentDelete() {
    this.permanentDelete = null;
  }

  /** An action that needs the server failed; say so, and note a lost connection. */
  private failedAction(action: MailNotice["action"], error: MailFailure) {
    this.notice = { action, error };
    if (unreachable(error)) this.cut = true;
  }

  dismissNotice() {
    this.notice = null;
  }

  // Accounts ------------------------------------------------------------------

  /** An account was added by the setup form: read the list and watch its inbox. */
  async accountAdded(account: MailAccountV1) {
    await this.loadAccounts();
    void callMail(() => commands.mailWatch(account.id, true), READ_TIMEOUT, this.lifetime.signal);
  }

  async updateAccount(update: MailAccountUpdateV1) {
    const outcome = await callMail(
      () => commands.mailUpdateAccount(update),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.notice = { action: "account", error: outcome.error };
      return false;
    }
    this.accounts = this.accounts.map((account) =>
      account.id === outcome.value.id ? outcome.value : account,
    );
    return true;
  }

  /**
   * Changes an account and says why when it could not (T-779): the account
   * editor shows the reason beside the field instead of the page notice. The
   * list follows the native answer only.
   */
  async changeAccount(update: MailAccountUpdateV1): Promise<MailOutcome<MailAccountV1>> {
    const outcome = await callMail(
      () => commands.mailUpdateAccount(update),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return { ok: false, error: "unavailable" };
    if (outcome.ok) this.accountRenewed(outcome.value);
    return outcome;
  }

  /** An account native code changed (a new sign-in, T-779): show it as native holds it. */
  accountRenewed(account: MailAccountV1) {
    this.accounts = this.accounts.map((known) => (known.id === account.id ? account : known));
  }

  /**
   * Asks the account's server again with what is stored, changing nothing
   * (the Retry beside "Sign-in failed", T-779). Native code clears the
   * refusal when the server accepts; the folders read on the way are shown.
   */
  async retrySignIn(account: string): Promise<MailOutcome<null>> {
    const generation = this.generation;
    const outcome = await callMail(
      () => commands.mailSync(account),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted" || generation !== this.generation) {
      return { ok: false, error: "unavailable" };
    }
    if (!outcome.ok) return outcome;
    this.folderFailures = this.folderFailures.filter((id) => id !== account);
    this.folders = { ...this.folders, [account]: outcome.value };
    // The server accepted the sign-in, so native code no longer marks it.
    this.accounts = this.accounts.map((known) =>
      known.id === account ? { ...known, sign_in_failed: false } : known,
    );
    return { ok: true, value: null };
  }

  /**
   * Moves an account one place up (`-1`) or down (`1`) in the list. The
   * order is saved natively first; the list follows the answer.
   */
  async moveAccount(id: string, step: -1 | 1) {
    const from = this.accounts.findIndex((account) => account.id === id);
    if (from < 0) return false;
    return this.placeAccount(id, from + step);
  }

  /** Puts an account at a position in one saved order (a drag across several rows is one write). */
  async placeAccount(id: string, to: number) {
    const ids = this.accounts.map((account) => account.id);
    const from = ids.indexOf(id);
    if (from < 0 || to < 0 || to >= ids.length || to === from) return false;
    const order = ids.toSpliced(from, 1).toSpliced(to, 0, id);
    const outcome = await callMail(
      () => commands.mailSetAccountOrder(order),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.notice = { action: "order", error: outcome.error };
      return false;
    }
    this.accounts = order.flatMap((key) => {
      const account = this.accounts.find((candidate) => candidate.id === key);
      return account ? [account] : [];
    });
    return true;
  }

  // Snooze (T-711) ------------------------------------------------------------

  async loadSnoozed() {
    const outcome = await callMail(
      () => commands.mailSnoozed(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === true) this.snoozed = outcome.value;
  }

  /** When the message comes back, if it is snoozed. */
  snoozedUntil(row: MailRow): number | null {
    const id = row.message.message_id?.replace(/^<|>$/gu, "");
    if (!id) return null;
    return (
      this.snoozed.find((entry) => entry.account === row.account && entry.message_id === id)
        ?.until ?? null
    );
  }

  /** Only messages with a Message-ID can be found again to bring them back. */
  canSnooze(rows: readonly MailRow[]) {
    return rows.length > 0 && rows.every((row) => Boolean(row.message.message_id));
  }

  /**
   * Snoozes messages until `at`: they move to the account's Snoozed folder
   * and come back to the Inbox, unread, then.
   */
  async snooze(rows: readonly MailRow[], at: Date) {
    if (!this.canSnooze(rows)) return false;
    const until = Math.floor(at.getTime() / 1000);
    this.markPending(rows, true);
    let allOk = true;
    for (const group of this.grouped(rows)) {
      const outcome = await callMail(
        () =>
          commands.mailSnooze(
            group.account,
            group.folder,
            group.rows.map((row) => ({
              uid: row.message.uid,
              message_id: row.message.message_id ?? "",
            })),
            until,
          ),
        WRITE_TIMEOUT,
        this.lifetime.signal,
      );
      if (outcome.ok === "aborted") return false;
      if (!outcome.ok) {
        allOk = false;
        this.failedAction("snooze", outcome.error);
        continue;
      }
      this.patchRows(group.rows, () => null);
    }
    this.markPending(rows, false);
    if (allOk) this.clearSelection();
    void this.loadSnoozed();
    return allOk;
  }

  /** Brings a snoozed message back to the Inbox now. */
  async unsnooze(row: MailRow) {
    const id = row.message.message_id?.replace(/^<|>$/gu, "");
    if (!id) return false;
    const outcome = await callMail(
      () => commands.mailUnsnooze(row.account, id),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.notice = { action: "snooze", error: outcome.error };
      return false;
    }
    this.snoozed = this.snoozed.filter(
      (entry) => entry.account !== row.account || entry.message_id !== id,
    );
    if (this.open?.row.key === row.key) this.open = null;
    this.patchRows([row], () => null);
    return true;
  }

  // Send later (T-706) --------------------------------------------------------

  async loadScheduled() {
    const outcome = await callMail(
      () => commands.mailScheduled(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok !== true) return;
    this.scheduled = outcome.value;
    if (this.showScheduled && outcome.value.length === 0) this.showScheduled = false;
  }

  /** Shows the scheduled messages in the list column. */
  openScheduled() {
    this.showScheduled = true;
    this.savedSearch = null;
    this.open = null;
    this.clearSelection();
    void this.loadScheduled();
  }

  private scheduledFailed(error: MailFailure) {
    this.notice = { action: "scheduled", error };
    return false;
  }

  /** Sends a scheduled message at once (or tries a stopped one again). */
  async sendScheduledNow(id: string) {
    const outcome = await callMail(
      () => commands.mailReschedule(id, Math.floor(Date.now() / 1000)),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) return this.scheduledFailed(outcome.error);
    void this.loadScheduled();
    return true;
  }

  /** Cancels a scheduled message: it is removed and never sent. */
  async cancelScheduled(id: string) {
    const outcome = await callMail(
      () => commands.mailCancelScheduled(id),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) return this.scheduledFailed(outcome.error);
    this.scheduled = this.scheduled.filter((item) => item.id !== id);
    return true;
  }

  /**
   * Opens a scheduled message in the composer. It is taken off the schedule
   * first, so it cannot go out while it is being changed; sending or
   * scheduling it again is the person's choice.
   */
  async editScheduled(id: string) {
    const item = this.scheduled.find((candidate) => candidate.id === id);
    const fetched = await callMail(
      () => commands.mailScheduledDraft(id),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (fetched.ok === "aborted") return false;
    if (!fetched.ok) return this.scheduledFailed(fetched.error);
    if (!(await this.cancelScheduled(id))) return false;
    const draft = fetched.value;
    const account = this.account(item?.account ?? "") ?? this.defaultAccount();
    if (!account) return false;
    this.closeCompose();
    this.open = null;
    const session = new ComposeSession(
      {
        account: account.id,
        to: formatAddresses(draft.to),
        cc: formatAddresses(draft.cc),
        bcc: formatAddresses(draft.bcc),
        subject: draft.subject,
        // The text part of a rich message is its Markdown (T-698).
        text: draft.text,
        in_reply_to: draft.in_reply_to,
        references: [...draft.references],
      },
      () => this.accounts,
    );
    if (draft.html) session.format = "markdown";
    session.attachments = draft.attachments.map((attachment) => ({
      ...attachment,
      size: Math.floor((attachment.data_base64.length * 3) / 4),
    }));
    this.compose = session;
    return true;
  }

  // Saved searches (T-701) ----------------------------------------------------

  async loadSavedSearches() {
    const outcome = await callMail(
      () => commands.mailSavedSearches(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === true) this.savedSearches = outcome.value;
  }

  /** The AI wrote the list: read it, and leave a search that is gone. */
  private async reloadSavedSearches() {
    await this.loadSavedSearches();
    const open = this.savedSearch;
    if (open && !this.savedSearches.some((search) => search.id === open)) {
      void this.select(ALL_INBOXES, "INBOX");
    }
  }

  private async storeSearches(next: readonly MailSavedSearchV1[]) {
    const outcome = await callMail(
      () => commands.mailSetSavedSearches([...next]),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.notice = { action: "search", error: outcome.error };
      return false;
    }
    this.savedSearches = next;
    return true;
  }

  /** The current search and filter can be saved: one of them chooses something. */
  get canSaveSearch() {
    return (
      !this.savedSearch &&
      (this.searchText.trim().length > 0 || this.listFilter !== "all") &&
      this.savedSearches.length < MAX_SAVED_SEARCHES
    );
  }

  /** Saves the current search and filter under `name`; it opens at once. */
  async saveSearch(name: string) {
    const search: MailSavedSearchV1 = {
      id: `s-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
      name: name.trim().slice(0, MAX_SEARCH_NAME),
      query: this.searchText.trim(),
      filter: this.listFilter,
      everywhere: this.searchAll && this.searchText.trim().length > 0,
    };
    if (!(await this.storeSearches([...this.savedSearches, search]))) return false;
    this.savedSearch = search.id;
    return true;
  }

  async removeSavedSearch(id: string) {
    const done = await this.storeSearches(this.savedSearches.filter((search) => search.id !== id));
    if (done && this.savedSearch === id) void this.select(ALL_INBOXES, "INBOX");
    return done;
  }

  /**
   * Shows a saved search: its query over the inboxes (or every folder), with
   * its filter. Nothing is kept from the last time: the search runs again.
   */
  openSavedSearch(id: string) {
    const search = this.savedSearches.find((candidate) => candidate.id === id);
    if (!search) return Promise.resolve();
    this.threadIndex.reset();
    this.selection = { account: ALL_INBOXES, folder: "INBOX" };
    this.syncWatch();
    this.savedSearch = search.id;
    this.showScheduled = false;
    this.listFilter = search.filter;
    this.searchAll = search.everywhere;
    this.searchText = search.query;
    this.query = search.query;
    this.open = null;
    this.clearSelection();
    this.notice = null;
    return this.loadList();
  }

  /**
   * Forgets the cache encryption key and removes all cached messages on this
   * device. Accounts, folders and passwords stay.
   */
  async clearCache(): Promise<MailOutcome<null>> {
    const outcome = await callMail(
      () => commands.mailClearCache(),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return { ok: false, error: "unavailable" };
    if (outcome.ok) {
      // The stored mail is gone: nothing this device kept in memory may outlive it.
      this.forgetMessages();
      for (const listener of cacheClearedListeners) listener(this);
    }
    return outcome;
  }

  /** Removes the account and its cache; the list follows the answer. */
  async removeAccount(id: string) {
    const outcome = await callMail(
      () => commands.mailRemoveAccount(id),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.notice = { action: "account", error: outcome.error };
      return false;
    }
    await this.loadAccounts();
    return true;
  }

  // Compose -------------------------------------------------------------------

  /**
   * The account a new message starts from when no single account is open: the
   * default chosen in Settings, or the first account when that id is empty or
   * the account has been removed.
   */
  private defaultAccount() {
    return this.account(preferences.value("mail.default_account")) ?? this.accounts[0];
  }

  /** Starts a message; a reply or forward reads the open message. */
  startCompose(mode: ComposeMode): boolean {
    const original = mode === "new" ? undefined : (this.open?.body ?? undefined);
    if (mode !== "new" && !original) return false;
    const accountId =
      mode === "new"
        ? this.selection.account !== ALL_INBOXES
          ? this.selection.account
          : (this.defaultAccount()?.id ?? "")
        : this.open!.row.account;
    const account = this.account(accountId) ?? this.defaultAccount();
    if (!account) return false;
    this.closeCompose();
    this.compose = new ComposeSession(composeFor(mode, account, original), () => this.accounts);
    return true;
  }

  /**
   * Starts a new message from a parsed `mailto:` link. Only the fields the
   * link may set are used; the signature of the account the message is from
   * goes below the body as in any new message.
   */
  startComposeFromLink(link: MailtoV1): boolean {
    if (this.accounts.length === 0) return false;
    // A link never replaces a message that has text in it: it waits for the
    // person to choose (save it as a draft, discard it, or keep writing).
    if (this.compose?.dirty) {
      this.pendingLink = link;
      return true;
    }
    return this.openLink(link, true);
  }

  /**
   * Answers the waiting link: with `saveDraft` the open message is stored in
   * Drafts first and the link opens only when that worked; without it the open
   * message is discarded.
   */
  async acceptPendingLink(saveDraft: boolean): Promise<boolean> {
    const link = this.pendingLink;
    if (!link) return false;
    const current = this.compose;
    if (current?.busy) return false;
    if (saveDraft && current && !(await current.saveDraft())) {
      this.notice = { action: "open", error: current.failure ?? "unavailable" };
      return false;
    }
    // Another link may have replaced this one while the draft was saving.
    if (this.pendingLink !== link) return false;
    this.pendingLink = null;
    return this.openLink(link, saveDraft);
  }

  /** Keeps the open message and forgets the waiting link. */
  dismissPendingLink() {
    this.pendingLink = null;
  }

  /** `keep`: the open message is stored in Drafts if it has unsaved text; otherwise discarded. */
  private openLink(link: MailtoV1, keep: boolean): boolean {
    const accountId =
      this.selection.account !== ALL_INBOXES
        ? this.selection.account
        : (this.defaultAccount()?.id ?? "");
    const account = this.account(accountId) ?? this.defaultAccount();
    if (!account) return false;
    const blank = composeFor("new", account);
    const text = link.body ? withSignature(`${link.body}\n`, signatureText(account)) : blank.text;
    if (keep) this.closeCompose();
    else this.discardCompose();
    this.open = null;
    this.compose = new ComposeSession(
      {
        ...blank,
        to: link.to.join(", "),
        cc: link.cc.join(", "),
        bcc: link.bcc.join(", "),
        subject: link.subject,
        text,
      },
      () => this.accounts,
    );
    return true;
  }

  /** A `mailto:` link inside a message: Rust parses it, then the message is started. */
  async composeFromLink(url: string): Promise<boolean> {
    const outcome = await callMail(
      () => commands.mailParseMailto(url),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (outcome.ok === "aborted") return false;
    if (!outcome.ok) {
      this.notice = { action: "open", error: outcome.error };
      return false;
    }
    return this.startComposeFromLink(outcome.value);
  }

  /**
   * Closes the message being written (Back, another conversation, a new
   * message). Unsaved text is stored in Drafts first, so closing never loses
   * it (T-705); the store lets go of the session once that save settled.
   */
  closeCompose() {
    const current = this.compose;
    this.compose = null;
    if (!current) return;
    void current.flush().finally(() => current.dispose());
  }

  /** Whether `folder` is the account's Drafts folder. */
  isDrafts(account: string, folder: string): boolean {
    return this.roleFolder(account, "drafts")?.path === folder;
  }

  /**
   * Takes a stored draft up again to write on, save or send (T-743): its
   * fields, format and attachments go into the compose pane, and its copy in
   * Drafts is the one the next save replaces and sending removes.
   */
  async resumeDraft(row: MailRow): Promise<boolean> {
    if (this.open?.row.key !== row.key || this.open.state !== "ready") await this.openRow(row);
    const current = this.open;
    if (current?.row.key !== row.key || current.state !== "ready" || !current.body) return false;
    const body = current.body;
    // An encrypted draft that did not open has no text to write on: saving
    // it again would replace it with an empty one.
    if (body.security?.encrypted && body.security.problem) return false;
    this.closeCompose();
    const session = ComposeSession.resume(draftCompose(row.account, body), () => this.accounts);
    // It was stored encrypted, so it stays so when saved again (T-751).
    if (body.security?.encrypted) {
      session.protect({ protocol: body.security.protocol, sign: false, encrypt: true });
    }
    this.compose = session;
    this.open = null;
    for (const attachment of body.attachments) {
      if (attachment.inline) continue;
      if (this.compose !== session) return false;
      await session.attachStored(row.folder, row.message.uid, attachment.part);
    }
    session.saved = true;
    return this.compose === session;
  }

  /** A mail window (T-714) goes on with a message handed over from Mail. */
  resumeCompose(handed: MailWindowComposeV1) {
    this.closeCompose();
    this.compose = ComposeSession.resume(handed, () => this.accounts);
  }

  /** A mail window (T-714) opens the message it was handed. */
  openMessage(account: string, folder: string, message: MailMessageV1) {
    return this.openRow({ key: rowKey(account, folder, message.uid), account, folder, message });
  }

  /** The message moved to a mail window (T-714): it is neither stored nor
   *  discarded here, since that window goes on with it. */
  releaseCompose() {
    const current = this.compose;
    this.compose = null;
    current?.dispose();
  }

  /** The person discarded the message: nothing is stored, and its copy in Drafts goes. */
  discardCompose() {
    const current = this.compose;
    this.compose = null;
    if (!current) return;
    void current.discard().finally(() => current.dispose());
  }
}
