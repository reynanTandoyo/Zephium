import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { MailChanged, MailMessageV1 } from "$shared/ipc/bindings";
import { account, folder, message } from "./fixtures";

const host = vi.hoisted(() => ({
  changed: null as null | ((event: { payload: unknown }) => void),
  showInbox: null as null | (() => void),
  accounts: vi.fn(),
  folders: vi.fn(),
  sync: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  move: vi.fn(),
  del: vi.fn(),
  search: vi.fn(),
  searchStop: vi.fn((_account?: string) => Promise.resolve({ status: "ok" as const, data: null })),
  searchCached: vi.fn((_account?: string | null, _folder?: string | null, _query?: string) =>
    Promise.resolve({
      status: "ok" as const,
      data: { messages: [] as MailMessageV1[], next_before: null, total: 0, from_cache: true },
    }),
  ),
  removeAccount: vi.fn(),
  watch: vi.fn(),
  watchFolder: vi.fn(() => Promise.resolve({ status: "ok" as const, data: null })),
  images: vi.fn(),
  order: vi.fn(),
  parse: vi.fn(),
  copy: vi.fn(),
  source: vi.fn(),
  createFolder: vi.fn(),
  renameFolder: vi.fn(),
  deleteFolder: vi.fn(),
  impact: vi.fn(),
  markRead: vi.fn(),
  empty: vi.fn(),
  draftAttachment: vi.fn(),
  saveDraft: vi.fn(),
  keyStatus: vi.fn(),
  listsChanged: null as null | ((event: { payload: unknown }) => void),
  searches: vi.fn(),
  setSearches: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: host.accounts,
    mailFolders: host.folders,
    mailSync: host.sync,
    mailMessages: host.messages,
    mailMessage: host.message,
    mailSetFlags: host.setFlags,
    mailMove: host.move,
    mailDelete: host.del,
    mailSearch: host.search,
    mailSearchStop: host.searchStop,
    mailSearchCached: host.searchCached,
    mailRemoveAccount: host.removeAccount,
    mailWatch: host.watch,
    mailWatchFolder: host.watchFolder,
    mailFetchRemoteImages: host.images,
    mailSetAccountOrder: host.order,
    mailParseMailto: host.parse,
    mailCopy: host.copy,
    mailSource: host.source,
    mailCreateFolder: host.createFolder,
    mailRenameFolder: host.renameFolder,
    mailDeleteFolder: host.deleteFolder,
    mailFolderDeleteImpact: host.impact,
    mailMarkFolderRead: host.markRead,
    mailEmptyFolder: host.empty,
    mailDraftAttachment: host.draftAttachment,
    mailSaveDraft: host.saveDraft,
    mailCryptoKeyStatus: host.keyStatus,
    mailSavedSearches: host.searches,
    mailSetSavedSearches: host.setSearches,
  });
});
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    mailChanged: {
      listen: (listener: (event: { payload: unknown }) => void) => {
        host.changed = listener;
        return Promise.resolve(() => {
          host.changed = null;
        });
      },
    },
    mailListsChanged: {
      listen: (listener: (event: { payload: unknown }) => void) => {
        host.listsChanged = listener;
        return Promise.resolve(() => {
          host.listsChanged = null;
        });
      },
    },
    mailShowInbox: {
      listen: (listener: () => void) => {
        host.showInbox = listener;
        return Promise.resolve(() => {
          host.showInbox = null;
        });
      },
    },
  },
}));

const { MailStore, ALL_INBOXES } = await import("../mail.svelte");

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (error: string) => Promise.resolve({ status: "error" as const, error });
const page = (messages: MailMessageV1[], next: number | null = null) =>
  ok({ messages, next_before: next, total: messages.length, from_cache: false });

beforeEach(() => {
  // A compose pane closed by a test stores its text first; unless a test
  // answers it, that save is refused, as an unmocked command was before.
  host.saveDraft.mockImplementation(() => err("internal"));
  // A store reads its saved searches when it starts.
  host.searches.mockImplementation(() => ok([]));
});

afterEach(() => {
  for (const mock of Object.values(host)) {
    if (typeof mock === "function") (mock as ReturnType<typeof vi.fn>).mockReset();
  }
  host.changed = null;
  host.showInbox = null;
  host.listsChanged = null;
});

function twoAccounts() {
  host.accounts.mockReturnValue(ok([account("a1"), account("a2")]));
  host.folders.mockImplementation((id: string) =>
    ok([
      folder("Trash", "trash"),
      folder("INBOX", "inbox", id === "a1" ? 2 : 1),
      folder("Sent", "sent"),
      folder("Work"),
    ]),
  );
  host.messages.mockImplementation((id: string) =>
    page(
      id === "a1"
        ? [message(2, { date: 50 }), message(1, { date: 10 })]
        : [message(7, { date: 30 })],
    ),
  );
}

test("start subscribes first, reads accounts and folders, and shows the combined inbox", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  expect(host.changed).not.toBeNull();
  expect(store.accountsState).toBe("ready");
  expect(store.rows.map((row) => `${row.account}:${row.message.uid}`)).toEqual([
    "a1:2",
    "a2:7",
    "a1:1",
  ]);
  expect(store.unread).toBe(3);
  expect(store.foldersOf("a1").map((f) => f.role)).toEqual(["inbox", "sent", "trash", "other"]);
  store.dispose();
  expect(host.changed).toBeNull();
});

test("a failed account read is failed, and a failed list is reported with the cause", async () => {
  host.accounts.mockReturnValue(err("internal"));
  const store = new MailStore();
  await store.start();
  expect(store.accountsState).toBe("failed");
  store.dispose();

  twoAccounts();
  host.messages.mockReturnValue(err("offline"));
  const second = new MailStore();
  await second.start();
  expect(second.listState).toBe("failed");
  expect(second.listError).toBe("offline");
  second.dispose();
});

test("a request that never answers settles as a failure after its timeout", async () => {
  vi.useFakeTimers();
  host.accounts.mockReturnValue(new Promise(() => {}));
  const store = new MailStore();
  const started = store.start();
  await vi.advanceTimersByTimeAsync(31_000);
  await started;
  expect(store.accountsState).toBe("failed");
  store.dispose();
  vi.useRealTimers();
});

test("paging asks for the page before the cursor and merges without duplicates", async () => {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox")]));
  host.messages.mockReturnValueOnce(page([message(9, { date: 90 }), message(8, { date: 80 })], 8));
  const store = new MailStore();
  await store.start();
  expect(store.hasMore).toBe(true);
  host.messages.mockReturnValueOnce(
    page([message(8, { date: 80 }), message(7, { date: 70 })], null),
  );
  await store.loadMore();
  expect(host.messages).toHaveBeenLastCalledWith("a1", "INBOX", { before_uid: 8, limit: 50 });
  expect(store.rows.map((r) => r.message.uid)).toEqual([9, 8, 7]);
  expect(store.hasMore).toBe(false);
  store.dispose();
});

test("flags change only after the server accepted, and a refusal leaves the row alone", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const row = store.rows.find((r) => r.message.uid === 2)!;
  let release!: (value: unknown) => void;
  host.setFlags.mockReturnValueOnce(new Promise((resolve) => (release = resolve)));
  const done = store.setFlagged([row], true);
  expect(store.isPending(row.key)).toBe(true);
  expect(store.rows.find((r) => r.key === row.key)!.message.flags.flagged).toBe(false);
  release({ status: "ok", data: null });
  await done;
  expect(store.pending).toEqual([]);
  expect(store.rows.find((r) => r.key === row.key)!.message.flags.flagged).toBe(true);

  host.setFlags.mockReturnValueOnce(err("server_rejected"));
  expect(await store.setFlagged([row], false)).toBe(false);
  expect(store.rows.find((r) => r.key === row.key)!.message.flags.flagged).toBe(true);
  expect(store.notice).toEqual({ action: "flag", error: "server_rejected" });
  store.dispose();
});

test("move and delete drop rows only after success, one command per folder", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const mine = store.rows.filter((r) => r.account === "a1");
  host.move.mockReturnValueOnce(err("busy"));
  expect(await store.move(mine, "Work")).toBe(false);
  expect(store.rows).toHaveLength(3);
  host.move.mockReturnValueOnce(ok(null));
  await store.move(mine, "Work");
  expect(host.move).toHaveBeenLastCalledWith("a1", "INBOX", [2, 1], "Work");
  expect(store.rows.map((r) => r.account)).toEqual(["a2"]);
  host.del.mockReturnValueOnce(ok(null));
  await store.remove(store.rows);
  expect(host.del).toHaveBeenCalledWith("a2", "INBOX", [7], false);
  expect(store.rows).toEqual([]);
  store.dispose();
});

test("archive says so when the account has no archive folder", async () => {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox")]));
  host.messages.mockReturnValue(page([message(1)]));
  const store = new MailStore();
  await store.start();
  expect(await store.moveToRole(store.rows, "archive")).toBe(false);
  expect(store.notice).toEqual({ action: "archive", error: "no_folder" });
  expect(host.move).not.toHaveBeenCalled();
  store.dispose();
});

test("opening marks unseen mail read only after the body arrived and the server agreed", async () => {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox", 1)]));
  host.messages.mockReturnValue(
    page([
      message(1, {
        flags: { seen: false, flagged: false, answered: false, draft: false, deleted: false },
      }),
    ]),
  );
  const store = new MailStore();
  await store.start();
  const row = store.rows[0]!;
  host.message.mockReturnValueOnce(err("timeout"));
  await store.openRow(row);
  expect(store.open).toMatchObject({ state: "failed", error: "timeout" });
  expect(host.setFlags).not.toHaveBeenCalled();
  host.message.mockReturnValueOnce(
    ok({
      header: row.message,
      reply_to: [],
      text: "hi",
      html: null,
      truncated: false,
      attachments: [],
      inline_images: [],
      invitations: [],
    }),
  );
  host.setFlags.mockReturnValueOnce(ok(null));
  await store.openRow(row);
  expect(store.open?.state).toBe("ready");
  await vi.waitFor(() => expect(store.rows[0]!.message.flags.seen).toBe(true));
  expect(host.setFlags).toHaveBeenCalledWith("a1", "INBOX", [1], "seen", true);
  store.dispose();
});

test("a newer selection outranks a slower earlier answer", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  let slow!: (value: unknown) => void;
  host.messages.mockReturnValueOnce(new Promise((resolve) => (slow = resolve)));
  const first = store.select("a1", "INBOX");
  host.messages.mockReturnValueOnce(page([message(77, { date: 5 })]));
  await store.select("a1", "Work");
  slow({
    status: "ok",
    data: { messages: [message(1)], next_before: null, total: 1, from_cache: false },
  });
  await first;
  expect(store.rows.map((r) => r.message.uid)).toEqual([77]);
  store.dispose();
});

test("events refresh counts and the visible list; search results are left alone", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.folders.mockClear();
  host.messages.mockClear();
  const event: MailChanged = {
    account: "a1",
    kind: "new_mail",
    folder: "INBOX",
    unread: 3,
    new_messages: 1,
  };
  host.changed!({ payload: event });
  await vi.waitFor(() => expect(host.messages).toHaveBeenCalledTimes(2));
  expect(host.folders).toHaveBeenCalledWith("a1");

  host.search.mockReturnValue(ok([message(5)]));
  await store.search("invoice");
  host.messages.mockClear();
  host.changed!({ payload: event });
  await vi.waitFor(() => expect(host.folders).toHaveBeenCalled());
  expect(host.messages).not.toHaveBeenCalled();
  expect(store.searching).toBe(true);
  expect(host.search).toHaveBeenCalledWith("a1", "INBOX", "invoice");
  store.dispose();
});

test("selecting a folder other than the Inbox tells the desktop to watch it for new mail", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  expect(host.watchFolder).not.toHaveBeenCalled();
  await store.select("a1", "Sent");
  await vi.waitFor(() => expect(host.watchFolder).toHaveBeenLastCalledWith("a1", "Sent"));
  store.dispose();
});

test("selecting the Inbox clears the watch, and the combined view clears the account's", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "Sent");
  await store.select("a1", "INBOX");
  await vi.waitFor(() => expect(host.watchFolder).toHaveBeenLastCalledWith("a1", null));
  await store.select("a1", "Sent");
  host.watchFolder.mockClear();
  await store.select(ALL_INBOXES, "INBOX");
  await vi.waitFor(() => expect(host.watchFolder).toHaveBeenCalledWith("a1", null));
  expect(host.watchFolder.mock.calls).toEqual([["a1", null]]);
  store.dispose();
});

test("disposing the store clears the watch of the open folder", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a2", "Work");
  host.watchFolder.mockClear();
  store.dispose();
  await vi.waitFor(() => expect(host.watchFolder).toHaveBeenCalledWith("a2", null));
  expect(host.watchFolder.mock.calls).toEqual([["a2", null]]);
});

test("new mail in the open folder refreshes its list once, and another folder's does not", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "Sent");
  host.messages.mockClear();
  const sent: MailChanged = {
    account: "a1",
    kind: "new_mail",
    folder: "Sent",
    unread: 0,
    new_messages: 0,
  };
  host.changed!({ payload: sent });
  host.changed!({ payload: sent });
  await vi.waitFor(() => expect(host.messages).toHaveBeenCalledTimes(1));
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(host.messages).toHaveBeenCalledTimes(1);
  host.changed!({ payload: { ...sent, folder: "Work" } });
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(host.messages).toHaveBeenCalledTimes(1);
  store.dispose();
});

const saved = (...uids: number[]) =>
  ok({
    messages: uids.map((uid) => message(uid)),
    next_before: null,
    total: uids.length,
    from_cache: true,
  });
const uids = (store: InstanceType<typeof MailStore>) =>
  store.rows.map((row) => row.message.uid).toSorted((a, b) => a - b);

test("a search shows the saved hits at once, then the server answer replaces them", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  host.searchCached.mockReturnValue(saved(5));
  let answer: (value: unknown) => void = () => {};
  host.search.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
  const searching = store.search("invoice");
  await vi.waitFor(() => expect(uids(store)).toEqual([5]));
  expect(store.searching).toBe(true);
  expect(store.refreshing).toBe(true);
  answer({ status: "ok", data: [message(5), message(9)] });
  await searching;
  expect(uids(store)).toEqual([5, 9]);
  expect(store.refreshing).toBe(false);
  store.dispose();
});

test("server hits replace saved hits of the same message without duplicates", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  host.searchCached.mockReturnValue(saved(5, 4));
  host.search.mockReturnValue(ok([message(5), message(9)]));
  await store.search("invoice");
  // The server's 5 takes the saved row's place and 9 comes after; the saved 4
  // the server did not name stays, so no row moves under the reader (T-777).
  expect(store.rows.map((row) => row.message.uid)).toEqual([5, 4, 9]);
  expect(new Set(store.rows.map((row) => row.key)).size).toBe(store.rows.length);
  store.dispose();
});

test("a second query drops the answer of the first, saved and server alike", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  host.searchCached.mockImplementation(
    (_account?: string | null, _folder?: string | null, query?: string) =>
      saved(query === "first" ? 5 : 6),
  );
  let slow: (value: unknown) => void = () => {};
  host.search.mockImplementation((_account: string, _folder: string, query: string) =>
    query === "first"
      ? new Promise((resolve) => (slow = resolve))
      : ok([message(query === "first" ? 5 : 6)]),
  );
  const first = store.search("first");
  await vi.waitFor(() => expect(host.search).toHaveBeenCalledWith("a1", "INBOX", "first"));
  await store.search("second");
  expect(uids(store)).toEqual([6]);
  slow({ status: "ok", data: [message(5)] });
  await first;
  expect(uids(store)).toEqual([6]);
  store.dispose();
});

test("an offline search keeps the saved hits and says they are from the cache", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  host.searchCached.mockReturnValue(saved(5));
  host.search.mockReturnValue(err("offline"));
  await store.search("invoice");
  expect(uids(store)).toEqual([5]);
  expect(store.fromCache).toBe(true);
  store.dispose();
});

test("the accounts event rereads the list and drops folders of removed accounts", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.changed!({
    payload: { account: "a2", kind: "accounts", folder: null, unread: 0, new_messages: 0 },
  });
  await vi.waitFor(() => expect(store.accounts).toHaveLength(1));
  expect(Object.keys(store.folders)).toEqual(["a1"]);
  store.dispose();
});

test("removing an account waits for the answer and keeps it on failure", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.removeAccount.mockReturnValueOnce(err("internal"));
  expect(await store.removeAccount("a2")).toBe(false);
  expect(store.accounts).toHaveLength(2);
  expect(store.notice).toEqual({ action: "account", error: "internal" });
  store.dispose();
});

test("a reply needs an open message; a new message uses the selected account", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  expect(store.startCompose("reply")).toBe(false);
  await store.select("a2", "INBOX");
  expect(store.startCompose("new")).toBe(true);
  expect(store.compose?.account).toBe("a2");
  store.closeCompose();
  expect(store.compose).toBeNull();
  store.dispose();
});

async function openFirst() {
  twoAccounts();
  host.message.mockImplementation((_id: string, _folder: string, uid: number) =>
    ok({
      header: message(uid),
      reply_to: [],
      text: null,
      html: '<img src="https://img.example/a.png">',
      truncated: false,
      attachments: [],
      inline_images: [],
      invitations: [],
    }),
  );
  const store = new MailStore();
  await store.start();
  await store.openRow(store.rows[0]!);
  return store;
}

const pixel = "data:image/png;base64,iVBORw0KGgo=";

test("remote images are asked for once per message and arrive as data urls", async () => {
  const store = await openFirst();
  expect(store.open?.remote.state).toBe("idle");
  host.images.mockReturnValue(ok([{ url: "https://img.example/a.png", data_url: pixel }]));
  expect(
    await store.loadRemoteImages(["https://img.example/a.png", "https://img.example/a.png"]),
  ).toBe(true);
  expect(host.images).toHaveBeenCalledExactlyOnceWith("a1", "INBOX", 2, [
    "https://img.example/a.png",
  ]);
  expect(store.open?.remote.state).toBe("ready");
  expect(store.open?.remote.images["https://img.example/a.png"]).toBe(pixel);
  store.dispose();
});

test("at most 24 images are requested, and nothing is asked when there are none", async () => {
  const store = await openFirst();
  host.images.mockReturnValue(ok([]));
  expect(await store.loadRemoteImages([])).toBe(false);
  expect(host.images).not.toHaveBeenCalled();
  const many = Array.from({ length: 40 }, (_, n) => `https://img.example/${n}.png`);
  await store.loadRemoteImages(many);
  expect(host.images.mock.calls[0]![3]).toHaveLength(24);
  store.dispose();
});

test("a failed image fetch is recorded with its cause and can be retried", async () => {
  const store = await openFirst();
  host.images.mockReturnValueOnce(err("offline"));
  expect(await store.loadRemoteImages(["https://img.example/a.png"])).toBe(false);
  expect(store.open?.remote).toMatchObject({ state: "failed", error: "offline" });
  host.images.mockReturnValueOnce(ok([{ url: "https://img.example/a.png", data_url: pixel }]));
  expect(await store.loadRemoteImages(["https://img.example/a.png"])).toBe(true);
  expect(store.open?.remote.state).toBe("ready");
  store.dispose();
});

test("images that arrive after another message was opened are dropped", async () => {
  const store = await openFirst();
  let release: (value: unknown) => void = () => {};
  host.images.mockReturnValue(new Promise((resolve) => (release = resolve)));
  const pending = store.loadRemoteImages(["https://img.example/a.png"]);
  await store.openRow(store.rows[1]!);
  release(ok([{ url: "https://img.example/a.png", data_url: pixel }]));
  expect(await pending).toBe(false);
  expect(store.open?.row.key).toBe(store.rows[1]!.key);
  expect(store.open?.remote.state).toBe("idle");
  store.dispose();
});

test("moving an account saves the whole order first and the list follows the answer", async () => {
  host.accounts.mockReturnValue(ok([account("a1"), account("a2"), account("a3")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox")]));
  host.messages.mockReturnValue(page([]));
  const store = new MailStore();
  await store.start();
  host.order.mockReturnValue(ok(null));
  expect(await store.moveAccount("a3", -1)).toBe(true);
  expect(host.order).toHaveBeenCalledWith(["a1", "a3", "a2"]);
  expect(store.accounts.map((a) => a.id)).toEqual(["a1", "a3", "a2"]);
  expect(await store.moveAccount("a1", -1)).toBe(false);
  expect(await store.moveAccount("a2", 1)).toBe(false);
  expect(await store.moveAccount("nope", 1)).toBe(false);
  expect(host.order).toHaveBeenCalledTimes(1);
  store.dispose();
});

test("a refused reorder leaves the list as it was and says so", async () => {
  host.accounts.mockReturnValue(ok([account("a1"), account("a2")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox")]));
  host.messages.mockReturnValue(page([]));
  const store = new MailStore();
  await store.start();
  host.order.mockReturnValue(err("busy"));
  expect(await store.moveAccount("a2", -1)).toBe(false);
  expect(store.accounts.map((a) => a.id)).toEqual(["a1", "a2"]);
  expect(store.notice).toEqual({ action: "order", error: "busy" });
  store.dispose();
});

const cached = (messages: MailMessageV1[]) =>
  ok({ messages, next_before: null, total: messages.length, from_cache: true });

test("offline shows when the list came from the cache and goes when a live page arrives", async () => {
  twoAccounts();
  host.messages.mockImplementation(() => cached([message(1)]));
  const store = new MailStore();
  await store.start();
  expect(store.fromCache).toBe(true);
  expect(store.offline).toBe(true);
  host.messages.mockImplementation(() => page([message(1)]));
  await store.loadList();
  expect(store.offline).toBe(false);
  store.dispose();
});

test("a sync that cannot reach the server says offline, keeps the cached folders and recovers", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  expect(store.offline).toBe(false);
  host.sync.mockReturnValue(err("offline"));
  host.messages.mockImplementation(() => cached([message(2)]));
  await store.sync();
  expect(store.offline).toBe(true);
  expect(store.notice).toEqual({ action: "sync", error: "unavailable" });
  expect(store.foldersOf("a1").length).toBeGreaterThan(0);
  host.sync.mockImplementation((id: string) => host.folders(id));
  host.messages.mockImplementation(() => page([message(2)]));
  await store.sync();
  expect(store.offline).toBe(false);
  store.dispose();
});

test("an action that needs the server fails visibly offline and changes nothing", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const row = store.rows[0]!;
  expect(store.offline).toBe(false);
  host.setFlags.mockReturnValue(err("offline"));
  expect(await store.setFlagged([row], true)).toBe(false);
  expect(store.notice).toEqual({ action: "flag", error: "offline" });
  expect(store.rows.find((r) => r.key === row.key)?.message.flags.flagged).toBe(false);
  expect(store.offline).toBe(true);
  host.move.mockReturnValue(err("timeout"));
  expect(await store.move([row], "Work")).toBe(false);
  expect(store.notice).toEqual({ action: "move", error: "timeout" });
  expect(store.rows.some((r) => r.key === row.key)).toBe(true);
  store.dispose();
});

test("a server refusal is not offline", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.setFlags.mockReturnValue(err("server_rejected"));
  await store.setFlagged([store.rows[0]!], true);
  expect(store.notice?.error).toBe("server_rejected");
  expect(store.offline).toBe(false);
  store.dispose();
});

test("a body that is not cached and cannot be fetched offline fails with the cause", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.message.mockReturnValue(err("offline"));
  await store.openRow(store.rows[0]!);
  expect(store.open).toMatchObject({ state: "failed", error: "offline" });
  expect(store.offline).toBe(true);
  store.dispose();
});

const link = {
  to: ["ann@example.org", "bob@example.org"],
  cc: ["cy@example.org"],
  bcc: [],
  subject: "Hello",
  body: "Line one",
};

test("a mailto link starts a message from the selected account with only its own fields", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a2", "INBOX");
  expect(store.startComposeFromLink({ ...link, body: "" })).toBe(true);
  expect(store.compose).toMatchObject({
    account: "a2",
    to: "ann@example.org, bob@example.org",
    cc: "cy@example.org",
    bcc: "",
    subject: "Hello",
  });
  store.closeCompose();
  expect(store.startComposeFromLink(link)).toBe(true);
  expect(store.compose?.text).toBe("Line one\n");
  store.dispose();
});

test("a mailto link never replaces a message that has text; the person chooses", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  store.startCompose("new");
  const mine = store.compose!;
  mine.text = "Dear Ann, I am still writing this";
  mine.edited();
  expect(store.startComposeFromLink(link)).toBe(true);
  // Nothing was replaced; the link waits.
  expect(store.compose).toBe(mine);
  expect(store.compose?.text).toBe("Dear Ann, I am still writing this");
  expect(store.pendingLink).toEqual(link);
  // Keep writing: the link is dropped, the message stays.
  store.dismissPendingLink();
  expect(store.pendingLink).toBeNull();
  expect(store.compose).toBe(mine);
  store.dispose();
});

test("a waiting link opens after the open message was saved as a draft, and only if that worked", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  store.startCompose("new");
  const mine = store.compose!;
  mine.to = "ann@example.org";
  mine.text = "Unsent words";
  mine.edited();
  store.startComposeFromLink(link);
  const saveDraft = vi.spyOn(mine, "saveDraft");
  saveDraft.mockImplementationOnce(async () => {
    mine.failure = "offline";
    return false;
  });
  expect(await store.acceptPendingLink(true)).toBe(false);
  // The draft was not stored, so the message is still there and the link still waits.
  expect(store.compose).toBe(mine);
  expect(store.pendingLink).toEqual(link);
  expect(store.notice).toEqual({ action: "open", error: "offline" });
  saveDraft.mockImplementationOnce(async () => true);
  expect(await store.acceptPendingLink(true)).toBe(true);
  expect(store.pendingLink).toBeNull();
  expect(store.compose).not.toBe(mine);
  expect(store.compose?.subject).toBe("Hello");
  store.dispose();
});

test("discarding opens a waiting link at once, and an untouched message lets it through", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  store.startCompose("new");
  store.compose!.text = "something";
  store.compose!.edited();
  store.startComposeFromLink(link);
  expect(await store.acceptPendingLink(false)).toBe(true);
  expect(store.compose?.subject).toBe("Hello");
  expect(store.pendingLink).toBeNull();
  // An untouched message has nothing to lose: the link opens straight away.
  store.startCompose("new");
  expect(store.startComposeFromLink(link)).toBe(true);
  expect(store.pendingLink).toBeNull();
  store.dispose();
});

test("deleting where there is no Trash removes nothing until the person confirms", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const rows = store.rows.filter((r) => r.account === "a1");
  host.del.mockReturnValueOnce(err("no_trash"));
  expect(await store.remove(rows)).toBe(false);
  // No failure notice and no row removed: a question is waiting instead.
  expect(store.notice).toBeNull();
  expect(store.rows.filter((r) => r.account === "a1")).toHaveLength(2);
  expect(store.permanentDelete?.map((r) => r.message.uid)).toEqual([2, 1]);
  expect(host.del).toHaveBeenLastCalledWith("a1", "INBOX", [2, 1], false);
  expect(store.pending).toEqual([]);
  // No: the question goes away and nothing else is sent.
  store.cancelPermanentDelete();
  expect(store.permanentDelete).toBeNull();
  expect(host.del).toHaveBeenCalledTimes(1);
  // Yes: only now is the permanent flag sent.
  host.del.mockReturnValueOnce(err("no_trash"));
  await store.remove(rows);
  host.del.mockReturnValueOnce(ok(null));
  expect(await store.confirmPermanentDelete()).toBe(true);
  expect(host.del).toHaveBeenLastCalledWith("a1", "INBOX", [2, 1], true);
  expect(store.permanentDelete).toBeNull();
  expect(store.rows.filter((r) => r.account === "a1")).toEqual([]);
  store.dispose();
});

test("a refusal of the confirmed delete is a plain failure and never asks again", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const rows = store.rows.filter((r) => r.account === "a1");
  host.del.mockReturnValueOnce(err("no_trash"));
  await store.remove(rows);
  host.del.mockReturnValueOnce(err("no_trash"));
  expect(await store.confirmPermanentDelete()).toBe(false);
  expect(store.permanentDelete).toBeNull();
  expect(store.notice).toEqual({ action: "delete", error: "no_trash" });
  store.dispose();
});

test("a mailto link without any account starts nothing", () => {
  const store = new MailStore();
  expect(store.startComposeFromLink(link)).toBe(false);
  expect(store.compose).toBeNull();
});

test("a link inside a message is parsed by Rust; a refused link starts nothing", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.parse.mockReturnValueOnce(ok(link));
  expect(await store.composeFromLink("mailto:ann@example.org")).toBe(true);
  expect(host.parse).toHaveBeenCalledWith("mailto:ann@example.org");
  expect(store.compose?.subject).toBe("Hello");
  store.closeCompose();
  host.parse.mockReturnValueOnce(err("invalid_input"));
  expect(await store.composeFromLink("mailto:a@example.org?subject=x%0D%0ABcc:evil")).toBe(false);
  expect(store.compose).toBeNull();
  expect(store.notice).toEqual({ action: "open", error: "invalid_input" });
  store.dispose();
});

test("a clicked new-mail toast goes back to every inbox", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "Sent");
  expect(store.current.combined).toBe(false);
  host.showInbox!();
  await vi.waitFor(() => expect(store.current.combined).toBe(true));
  expect(store.inboxRequests).toBe(1);
  store.dispose();
  expect(host.showInbox).toBeNull();
});

test("a second start refreshes quietly and keeps view, searchText, listScroll and rows", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  expect(host.accounts).toHaveBeenCalledTimes(1);
  expect(store.rows.length).toBeGreaterThan(0);

  store.view = "settings";
  store.searchText = "invoice";
  store.listScroll = 240;

  const resolvers: Array<(value: ReturnType<typeof page>) => void> = [];
  host.messages.mockImplementation(
    () =>
      new Promise((resolve) => {
        resolvers.push(resolve);
      }),
  );

  const pending = store.start();
  await vi.waitFor(() => expect(resolvers.length).toBe(2));
  expect(host.accounts).toHaveBeenCalledTimes(1);
  expect(store.accountsState).toBe("ready");
  expect(store.listState).toBe("ready");
  expect(store.rows.length).toBeGreaterThan(0);
  expect(store.view).toBe("settings");
  expect(store.searchText).toBe("invoice");
  expect(store.listScroll).toBe(240);

  for (const resolve of resolvers) resolve(page([message(99)]));
  await pending;
  expect(store.listState).toBe("ready");
  expect(store.view).toBe("settings");
  expect(store.searchText).toBe("invoice");
  expect(store.listScroll).toBe(240);
  store.dispose();
});

// Copy and view source (T-356) ----------------------------------------------

test("copy sends one command per source folder and keeps the rows where they are", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const inbox = store.rows.filter((r) => r.account === "a1");
  const fromWork = { ...inbox[0]!, key: "a1/Work/5", folder: "Work", message: message(5) };
  host.copy.mockReturnValue(ok(null));
  let release!: (value: unknown) => void;
  host.copy.mockReturnValueOnce(new Promise((resolve) => (release = resolve)));
  const done = store.copy([...inbox, fromWork], { account: "a1", folder: "Archive" });
  // Pending while the server works; nothing claims the copy yet.
  expect(store.isPending(inbox[0]!.key)).toBe(true);
  release({ status: "ok", data: null });
  expect(await done).toBe(true);
  expect(host.copy).toHaveBeenCalledTimes(2);
  expect(host.copy).toHaveBeenNthCalledWith(1, "a1", "INBOX", [2, 1], "Archive");
  expect(host.copy).toHaveBeenNthCalledWith(2, "a1", "Work", [5], "Archive");
  expect(store.pending).toEqual([]);
  expect(store.rows).toHaveLength(3);
  expect(store.notice).toBeNull();
  store.dispose();
});

test("a refused copy keeps every row and says why", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const inbox = store.rows.filter((r) => r.account === "a1");
  host.copy.mockReturnValueOnce(err("server_rejected"));
  expect(await store.copy(inbox, { account: "a1", folder: "Work" })).toBe(false);
  expect(store.rows).toHaveLength(3);
  expect(store.pending).toEqual([]);
  expect(store.notice).toEqual({ action: "copy", error: "server_rejected" });
  store.dispose();
});

test("rows of another account or already in the folder are not sent", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  // Rows from two accounts cannot go to one account's folder: refused before sending.
  expect(await store.copy(store.rows, { account: "a1", folder: "Work" })).toBe(false);
  expect(store.notice).toEqual({ action: "copy", error: "cross_account" });
  expect(host.copy).not.toHaveBeenCalled();
  // Copying into the folder the rows are in sends nothing.
  store.dismissNotice();
  const inbox = store.rows.filter((r) => r.account === "a1");
  expect(await store.copy(inbox, { account: "a1", folder: "INBOX" })).toBe(true);
  expect(await store.copy([], { account: "a1", folder: "Work" })).toBe(true);
  expect(host.copy).not.toHaveBeenCalled();
  expect(store.notice).toBeNull();
  store.dispose();
});

test("view source returns the text and its cut mark, and a missing message fails", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  const row = store.rows.find((r) => r.message.uid === 2)!;
  host.source.mockReturnValueOnce(ok({ text: "From: a@example.com\r\n\r\nHi", truncated: true }));
  expect(await store.source(row)).toEqual({
    ok: true,
    value: { text: "From: a@example.com\r\n\r\nHi", truncated: true },
  });
  expect(host.source).toHaveBeenCalledWith("a1", "INBOX", 2);
  host.source.mockReturnValueOnce(err("not_found"));
  expect(await store.source(row)).toEqual({ ok: false, error: "not_found" });
  // Reading is not an action on the list: no notice, no offline mark.
  expect(store.notice).toBeNull();
  expect(store.offline).toBe(false);
  host.source.mockReturnValueOnce(err("offline"));
  expect(await store.source(row)).toEqual({ ok: false, error: "offline" });
  expect(store.offline).toBe(true);
  store.dispose();
});

// Folder actions (T-357) -----------------------------------------------------

/** One account with nested labels, and the store showing `Projects/Alpha`. */
async function inFolder(selected = "Projects/Alpha") {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(
    ok([
      folder("INBOX", "inbox"),
      folder("Sent", "sent"),
      folder("Trash", "trash", 3),
      folder("Projects"),
      folder("Projects/Alpha"),
    ]),
  );
  host.messages.mockReturnValue(page([message(4)]));
  const store = new MailStore();
  await store.start();
  await store.select("a1", selected);
  host.folders.mockClear();
  host.messages.mockClear();
  return store;
}

test("each folder command calls its binding and reads the folders again after success", async () => {
  const store = await inFolder("INBOX");
  host.createFolder.mockReturnValueOnce(ok("Projects/Beta"));
  expect(await store.createFolder("a1", "Projects", "Beta")).toBe("Projects/Beta");
  expect(host.createFolder).toHaveBeenCalledWith("a1", "Projects", "Beta");
  expect(host.folders).toHaveBeenCalledTimes(1);

  host.renameFolder.mockReturnValueOnce(ok("Projects/Gamma"));
  expect(await store.renameFolder("a1", "Projects/Alpha", "Gamma")).toBe("Projects/Gamma");
  // A rename keeps the folder under its parent.
  expect(host.renameFolder).toHaveBeenLastCalledWith("a1", "Projects/Alpha", "Projects", "Gamma");

  host.renameFolder.mockReturnValueOnce(ok("Alpha"));
  expect(await store.moveFolder("a1", "Projects/Alpha", null)).toBe("Alpha");
  // A move keeps the name and changes the parent.
  expect(host.renameFolder).toHaveBeenLastCalledWith("a1", "Projects/Alpha", null, "Alpha");

  host.impact.mockReturnValueOnce(ok({ messages: 12, subfolders: 1 }));
  expect(await store.deleteImpact("a1", "Projects")).toEqual({
    ok: true,
    value: { messages: 12, subfolders: 1 },
  });
  host.deleteFolder.mockReturnValueOnce(ok(null));
  expect(await store.deleteFolder("a1", "Projects", true)).toBe(true);
  expect(host.deleteFolder).toHaveBeenCalledWith("a1", "Projects", true);

  host.markRead.mockReturnValueOnce(ok(5));
  expect(await store.markFolderRead("a1", "INBOX")).toBe(5);
  expect(host.markRead).toHaveBeenCalledWith("a1", "INBOX");
  host.empty.mockReturnValueOnce(ok(3));
  expect(await store.emptyFolder("a1", "Trash", 3)).toBe(3);
  expect(host.empty).toHaveBeenCalledWith("a1", "Trash", 3);
  expect(host.folders).toHaveBeenCalledTimes(6);
  expect(store.notice).toBeNull();
  store.dispose();
});

test("the selection follows a renamed or moved folder and its subfolders", async () => {
  const store = await inFolder();
  host.renameFolder.mockReturnValueOnce(ok("Projects/Gamma"));
  await store.renameFolder("a1", "Projects/Alpha", "Gamma");
  expect(store.selection).toEqual({ account: "a1", folder: "Projects/Gamma" });
  await vi.waitFor(() =>
    expect(host.messages).toHaveBeenLastCalledWith("a1", "Projects/Gamma", {
      before_uid: null,
      limit: 50,
    }),
  );
  // Moving the parent carries the selected child along.
  host.renameFolder.mockReturnValueOnce(ok("Archive/Projects"));
  await store.moveFolder("a1", "Projects", "Archive");
  expect(store.selection).toEqual({ account: "a1", folder: "Archive/Projects/Gamma" });
  store.dispose();
});

test("deleting the selected folder or its parent selects the account's Inbox", async () => {
  const store = await inFolder();
  host.deleteFolder.mockReturnValueOnce(ok(null));
  await store.deleteFolder("a1", "Projects", true);
  expect(store.selection).toEqual({ account: "a1", folder: "INBOX" });
  store.dispose();

  const other = await inFolder();
  host.deleteFolder.mockReturnValueOnce(ok(null));
  // Deleting a folder that is not selected leaves the selection alone.
  await other.deleteFolder("a1", "Sent");
  expect(other.selection).toEqual({ account: "a1", folder: "Projects/Alpha" });
  other.dispose();
});

test("a refused folder command keeps the folders and the selection and says why", async () => {
  const store = await inFolder();
  host.renameFolder.mockReturnValueOnce(err("server_rejected"));
  expect(await store.renameFolder("a1", "Projects/Alpha", "Gamma")).toBeNull();
  expect(store.selection).toEqual({ account: "a1", folder: "Projects/Alpha" });
  expect(store.notice).toEqual({ action: "folder", error: "server_rejected" });
  expect(host.folders).not.toHaveBeenCalled();
  host.deleteFolder.mockReturnValueOnce(err("invalid_input"));
  expect(await store.deleteFolder("a1", "Projects/Alpha")).toBe(false);
  expect(store.selection).toEqual({ account: "a1", folder: "Projects/Alpha" });
  host.empty.mockReturnValueOnce(err("offline"));
  expect(await store.emptyFolder("a1", "Trash", 3)).toBeNull();
  expect(store.offline).toBe(true);
  expect(store.foldersOf("a1").map((f) => f.path)).toContain("Projects/Alpha");
  store.dispose();
});

test("system folders are protected and labels are not", async () => {
  const store = await inFolder();
  const byPath = (path: string) => store.foldersOf("a1").find((f) => f.path === path)!;
  expect(store.isProtected(byPath("INBOX"))).toBe(true);
  expect(store.isProtected(byPath("Sent"))).toBe(true);
  expect(store.isProtected(byPath("Trash"))).toBe(true);
  expect(store.isProtected(byPath("Projects/Alpha"))).toBe(false);
  store.dispose();
});

// Choosing several conversations (T-358) ------------------------------------

/** Five single-message conversations in one inbox, newest first: uids 5..1. */
// Background reads of the Inbox and Sent (T-397) ----------------------------

async function inboxSentWork() {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(
    ok([folder("INBOX", "inbox"), folder("Sent", "sent"), folder("Work")]),
  );
  host.messages.mockImplementation(() => page([message(1)]));
  const store = new MailStore();
  await store.start();
  return store;
}

const readFolders = () => host.messages.mock.calls.map((call) => call[1]);

test("Inbox and Sent are read two seconds after the folders arrive, one at a time", async () => {
  vi.useFakeTimers();
  const store = await inboxSentWork();
  await store.select("a1", "Work");
  host.messages.mockClear();
  // The Inbox read stays open until the test answers it: Sent must wait for it.
  let answer!: () => void;
  host.messages.mockImplementationOnce(
    () => new Promise((resolve) => (answer = () => resolve(page([message(1)])))),
  );
  await vi.advanceTimersByTimeAsync(1_999);
  expect(host.messages).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect(readFolders()).toEqual(["INBOX"]);
  answer();
  await vi.advanceTimersByTimeAsync(0);
  expect(readFolders()).toEqual(["INBOX", "Sent"]);
  expect(host.messages).toHaveBeenLastCalledWith("a1", "Sent", { before_uid: null, limit: 50 });
  store.dispose();
  vi.useRealTimers();
});

test("the folder on screen is not read in the background", async () => {
  vi.useFakeTimers();
  const store = await inboxSentWork();
  host.messages.mockClear();
  // The combined inbox is on screen: only Sent is read.
  await vi.advanceTimersByTimeAsync(2_000);
  expect(readFolders()).toEqual(["Sent"]);
  store.dispose();
  vi.useRealTimers();
});

test("no background read starts while a list load is pending", async () => {
  vi.useFakeTimers();
  const store = await inboxSentWork();
  host.messages.mockClear();
  host.messages.mockImplementation(() => new Promise(() => {}));
  void store.select("a1", "Work");
  await vi.advanceTimersByTimeAsync(2_000);
  expect(readFolders()).toEqual(["Work"]);
  store.dispose();
  vi.useRealTimers();
});

test("a folder is not read again in the background within a minute", async () => {
  vi.useFakeTimers();
  const store = await inboxSentWork();
  await store.select("a1", "Work");
  host.messages.mockClear();
  await vi.advanceTimersByTimeAsync(2_000);
  expect(readFolders()).toEqual(["INBOX", "Sent"]);
  // A counts event reads the folders again; the same two stay unread for a minute.
  host.changed?.({ payload: { account: "a1", kind: "counts", folder: null } });
  await vi.advanceTimersByTimeAsync(2_000);
  expect(readFolders()).toEqual(["INBOX", "Sent"]);
  await vi.advanceTimersByTimeAsync(60_000);
  host.changed?.({ payload: { account: "a1", kind: "counts", folder: null } });
  await vi.advanceTimersByTimeAsync(2_000);
  expect(readFolders()).toEqual(["INBOX", "Sent", "INBOX", "Sent"]);
  store.dispose();
  vi.useRealTimers();
});

test("dispose cancels background reads that are waiting or still in flight", async () => {
  vi.useFakeTimers();
  const store = await inboxSentWork();
  await store.select("a1", "Work");
  host.messages.mockClear();
  store.dispose();
  await vi.advanceTimersByTimeAsync(5_000);
  expect(host.messages).not.toHaveBeenCalled();

  const second = await inboxSentWork();
  await second.select("a1", "Work");
  host.messages.mockClear();
  host.messages.mockImplementationOnce(() => new Promise(() => {}));
  await vi.advanceTimersByTimeAsync(2_000);
  expect(readFolders()).toEqual(["INBOX"]);
  second.dispose();
  await vi.advanceTimersByTimeAsync(5_000);
  expect(readFolders()).toEqual(["INBOX"]);
  vi.useRealTimers();
});

test("a folder whose counts are not fresh shows none until the counts event brings them (T-497)", async () => {
  const stale = { ...folder("INBOX", "inbox", 5), counts_known: false };
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([stale, folder("Work", "other", 2)]));
  host.messages.mockReturnValue(page([message(1)]));
  const store = new MailStore();
  await store.start();
  expect(store.unread).toBe(0);
  expect(store.foldersOf("a1").find((f) => f.path === "INBOX")).toMatchObject({
    unread: 0,
    total: 0,
  });
  expect(store.inboxOf("a1")).toMatchObject({ unread: 5 });

  host.folders.mockReturnValue(ok([folder("INBOX", "inbox", 5), folder("Work", "other", 2)]));
  host.changed?.({ payload: { account: "a1", kind: "counts", folder: null } });
  await vi.waitFor(() => expect(store.unread).toBe(5));
  expect(store.foldersOf("a1").find((f) => f.path === "INBOX")).toMatchObject({ unread: 5 });
  store.dispose();
});

async function fiveThreads() {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox"), folder("Work")]));
  host.messages.mockReturnValue(
    page([5, 4, 3, 2, 1].map((uid) => message(uid, { date: uid * 10, subject: `S${uid}` }))),
  );
  const store = new MailStore();
  await store.start();
  return store;
}

const uidsOf = (rows: readonly { message: { uid: number } }[]) => rows.map((r) => r.message.uid);

test("toggling chooses and unchooses one conversation at a time", async () => {
  const store = await fiveThreads();
  const [t5, t4] = store.threads;
  store.toggleSelect(t5!);
  store.toggleSelect(t4!);
  expect([...store.selected]).toEqual([t5!.key, t4!.key]);
  store.toggleSelect(t5!);
  expect([...store.selected]).toEqual([t4!.key]);
  expect(store.anchor).toBe(t5!.key);
  store.selectOnly(t4!);
  expect([...store.selected]).toEqual([t4!.key]);
  store.dispose();
});

test("a range runs from the anchor in list order, either way", async () => {
  const store = await fiveThreads();
  const threads = store.threads;
  store.selectOnly(threads[1]!);
  store.selectRange(threads[3]!);
  expect(uidsOf(store.selectedRows())).toEqual([4, 3, 2]);
  store.selectRange(threads[0]!);
  expect(uidsOf(store.selectedRows())).toEqual([5, 4]);
  // Without an anchor a range is just the one conversation.
  store.clearSelection();
  store.selectRange(threads[2]!);
  expect(uidsOf(store.selectedRows())).toEqual([3]);
  store.dispose();
});

test("chosen rows flatten whole conversations", async () => {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox")]));
  host.messages.mockReturnValue(
    page([
      message(3, { date: 30, subject: "Re: Plan", in_reply_to: "<m1@x>", references: ["<m1@x>"] }),
      message(2, { date: 20, subject: "Other" }),
      message(1, { date: 10, subject: "Plan" }),
    ]),
  );
  const store = new MailStore();
  await store.start();
  expect(store.threads).toHaveLength(2);
  const [plan, other] = store.threads;
  store.toggleSelect(plan!);
  store.toggleSelect(other!);
  expect(uidsOf(store.selectedRows()).toSorted()).toEqual([1, 2, 3]);
  expect(uidsOf(store.actionRows()).toSorted()).toEqual([1, 2, 3]);
  store.dispose();
});

test("with one conversation or none chosen, actions fall back to the given, the only chosen or the open one", async () => {
  const store = await fiveThreads();
  const threads = store.threads;
  host.message.mockReturnValue(new Promise(() => {}));
  void store.openRow(threads[2]!.latest);
  expect(uidsOf(store.actionRows())).toEqual([3]);
  expect(uidsOf(store.actionRows(threads[4]))).toEqual([1]);
  store.selectOnly(threads[0]!);
  // One chosen conversation is not a multi-selection: the given one wins.
  expect(uidsOf(store.actionRows(threads[4]))).toEqual([1]);
  // With no fallback, the one chosen conversation wins over the open one (threads[2]).
  expect(uidsOf(store.actionRows())).toEqual(uidsOf(threads[0]!.rows));
  store.close();
  store.clearSelection();
  expect(store.actionRows()).toEqual([]);
  store.dispose();
});

test("changing folder, searching, moving and deleting clear the choice", async () => {
  const store = await fiveThreads();
  const choose = () => {
    store.toggleSelect(store.threads[0]!);
    store.toggleSelect(store.threads[1]!);
    expect(store.selected.size).toBe(2);
  };
  choose();
  await store.select("a1", "Work");
  expect(store.selected.size).toBe(0);
  expect(store.anchor).toBeNull();

  await store.select("a1", "INBOX");
  choose();
  host.search.mockReturnValue(ok([]));
  await store.search("x");
  expect(store.selected.size).toBe(0);
  await store.search("");

  choose();
  // A refused move keeps the choice; a done move clears it.
  host.move.mockReturnValueOnce(err("server_rejected"));
  await store.move(store.selectedRows(), "Work");
  expect(store.selected.size).toBe(2);
  host.move.mockReturnValueOnce(ok(null));
  await store.move(store.selectedRows(), "Work");
  expect(store.selected.size).toBe(0);

  choose();
  host.del.mockReturnValueOnce(ok(null));
  await store.remove(store.selectedRows());
  expect(store.selected.size).toBe(0);
  store.dispose();
});

test("a search everywhere reads every folder of every account, role folders first (T-700)", async () => {
  twoAccounts();
  host.search.mockImplementation((id: string, folder: string) =>
    ok(folder === "Sent" && id === "a2" ? [message(9, { date: 99 })] : []),
  );
  const store = new MailStore();
  await store.start();
  await store.search("from:ann has:attachment");
  // Only the open view (the combined inbox) without the switch.
  expect(host.search.mock.calls.map((call) => `${call[0]}/${call[1]}`)).toEqual([
    "a1/INBOX",
    "a2/INBOX",
  ]);
  host.search.mockClear();
  store.setSearchAll(true);
  await vi.waitFor(() => expect(host.search).toHaveBeenCalledTimes(8));
  // The accounts are searched side by side, each one folder at a time (T-777).
  const called = host.search.mock.calls.map((call) => `${call[0]}/${call[1]}`);
  expect(called.filter((source) => source.startsWith("a1/"))).toEqual([
    "a1/INBOX",
    "a1/Sent",
    "a1/Work",
    "a1/Trash",
  ]);
  expect(called.filter((source) => source.startsWith("a2/"))).toEqual([
    "a2/INBOX",
    "a2/Sent",
    "a2/Work",
    "a2/Trash",
  ]);
  expect(host.search.mock.calls.every((call) => call[2] === "from:ann has:attachment")).toBe(true);
  await vi.waitFor(() =>
    expect(store.rows.map((row) => `${row.account}/${row.folder}:${row.message.uid}`)).toEqual([
      "a2/Sent:9",
    ]),
  );
  // Turning it off while no search runs reads nothing.
  await store.search("");
  host.search.mockClear();
  store.setSearchAll(false);
  expect(host.search).not.toHaveBeenCalled();
  store.dispose();
});

test("a draft opens in the compose pane with its fields and attachments, and saving replaces it", async () => {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox"), folder("Drafts", "drafts")]));
  host.messages.mockReturnValue(page([]));
  const store = new MailStore();
  await store.start();
  const stored = message(5, {
    message_id: "<d1@example.com>",
    subject: "Plan",
    to: [{ name: "Bob", email: "bob@example.com" }],
    cc: [{ name: null, email: "carol@example.com" }],
    in_reply_to: "<orig@example.com>",
    references: ["<orig@example.com>"],
  });
  const row = { key: "a1/Drafts/5", account: "a1", folder: "Drafts", message: stored };
  expect(store.isDrafts("a1", "Drafts")).toBe(true);
  expect(store.isDrafts("a1", "INBOX")).toBe(false);
  host.message.mockReturnValueOnce(
    ok({
      header: stored,
      reply_to: [],
      text: "Draft text\nsecond line",
      html: "<html><body>Draft text<br/>second line</body></html>",
      truncated: false,
      attachments: [
        {
          part: 0,
          filename: "plan.pdf",
          content_type: "application/pdf",
          size: 4,
          content_id: null,
          inline: false,
        },
        {
          part: 1,
          filename: "logo.png",
          content_type: "image/png",
          size: 4,
          content_id: "logo",
          inline: true,
        },
      ],
      inline_images: [],
      invitations: [],
    }),
  );
  host.draftAttachment.mockReturnValueOnce(
    ok({ filename: "plan.pdf", content_type: "application/pdf", data_base64: "JVBERg==" }),
  );

  expect(await store.resumeDraft(row)).toBe(true);
  const compose = store.compose!;
  expect(store.open).toBeNull();
  expect(compose).toMatchObject({
    account: "a1",
    subject: "Plan",
    text: "Draft text\nsecond line",
    format: "plain",
    saved: true,
    stored: true,
  });
  expect(compose.to).toContain("bob@example.com");
  expect(compose.cc).toContain("carol@example.com");
  expect(host.draftAttachment).toHaveBeenCalledOnce();
  expect(host.draftAttachment).toHaveBeenCalledWith("a1", "Drafts", 5, 0);
  expect(compose.attachments.map((a) => a.filename)).toEqual(["plan.pdf"]);

  host.saveDraft.mockReturnValueOnce(ok("<d2@example.com>"));
  compose.text = "Draft text, edited";
  expect(await compose.saveDraft()).toBe(true);
  expect(host.saveDraft).toHaveBeenCalledWith(
    "a1",
    expect.objectContaining({ subject: "Plan", in_reply_to: "<orig@example.com>" }),
    "<d1@example.com>",
  );
  store.dispose();
});

test("an encrypted draft is taken up encrypted, and one that did not open is left alone (T-751)", async () => {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(ok([folder("INBOX", "inbox"), folder("Drafts", "drafts")]));
  host.messages.mockReturnValue(page([]));
  const store = new MailStore();
  await store.start();
  const stored = message(6, {
    message_id: "<d6@example.com>",
    subject: "Secret plan",
    to: [{ name: null, email: "bob@example.com" }],
  });
  const row = { key: "a1/Drafts/6", account: "a1", folder: "Drafts", message: stored };
  const body = (problem: "decrypt_failed" | null) =>
    ok({
      header: stored,
      reply_to: [],
      text: problem ? null : "Only for me",
      html: null,
      truncated: false,
      attachments: [],
      inline_images: [],
      invitations: [],
      security: { protocol: "openpgp" as const, encrypted: true, signature: null, problem },
    });

  host.message.mockReturnValueOnce(body("decrypt_failed"));
  expect(await store.resumeDraft(row)).toBe(false);
  expect(store.compose).toBeNull();

  store.open = null;
  host.message.mockReturnValueOnce(body(null));
  host.keyStatus.mockReturnValue(ok({ available: true, own: true, missing: [] }));
  expect(await store.resumeDraft(row)).toBe(true);
  const compose = store.compose!;
  expect(compose.text).toBe("Only for me");
  expect(compose.protection).toEqual({ protocol: "openpgp", sign: false, encrypt: true });

  host.saveDraft.mockReturnValueOnce(ok("<d7@example.com>"));
  compose.text = "Only for me, edited";
  expect(await compose.saveDraft()).toBe(true);
  expect(host.saveDraft).toHaveBeenCalledWith(
    "a1",
    expect.objectContaining({
      protection: { protocol: "openpgp", sign: false, encrypt: true },
    }),
    "<d6@example.com>",
  );
  store.dispose();
});

// T-760: a search over every account is not "offline" while the servers answer.

const { LIST_CONCURRENCY } = await import("../fan-out");

test("a search everywhere keeps at most a few reads in flight (T-760)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  let inFlight = 0;
  let most = 0;
  host.search.mockImplementation(async () => {
    inFlight += 1;
    most = Math.max(most, inFlight);
    await new Promise((resolve) => setTimeout(resolve, 5));
    inFlight -= 1;
    return { status: "ok" as const, data: [] as MailMessageV1[] };
  });
  store.searchAll = true;
  await store.search("QA");
  expect(host.search).toHaveBeenCalledTimes(8);
  expect(most).toBeLessThanOrEqual(LIST_CONCURRENCY);
  store.dispose();
});

test("a busy answer is retried, so an online search everywhere is not offline (T-760)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.searchCached.mockImplementation((id?: string | null, path?: string | null) =>
    id === "a1" && path === "Sent" ? saved(5) : saved(),
  );
  let busy = true;
  host.search.mockImplementation((id: string, path: string) => {
    if (id === "a1" && path === "Sent" && busy) {
      busy = false;
      return err("busy");
    }
    return ok(id === "a1" && path === "Sent" ? [message(5)] : []);
  });
  store.searchAll = true;
  await store.search("QA");
  const sent = host.search.mock.calls.filter((call) => call[0] === "a1" && call[1] === "Sent");
  expect(sent).toHaveLength(2);
  expect(uids(store)).toEqual([5]);
  expect(store.fromCache).toBe(false);
  expect(store.offline).toBe(false);
  expect(store.listError).toBeNull();
  store.dispose();
});

test("a source that fails while others answer is a partial result, not offline (T-760)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.searchCached.mockImplementation((id?: string | null, path?: string | null) =>
    id === "a2" && path === "INBOX" ? saved(7) : saved(),
  );
  host.search.mockImplementation((id: string, path: string) => {
    if (id === "a2" && path === "INBOX") return err("server_rejected");
    return ok(id === "a1" && path === "INBOX" ? [message(3)] : []);
  });
  store.searchAll = true;
  await store.search("QA");
  // The failed source keeps its saved hits; the others are the server's.
  expect(uids(store)).toEqual([3, 7]);
  expect(store.listState).toBe("ready");
  expect(store.fromCache).toBe(false);
  expect(store.offline).toBe(false);
  expect(store.listError).toBe("server_rejected");
  store.dispose();
});

test("a source that cannot reach its server in a mixed search still says offline (T-760)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  host.searchCached.mockImplementation((id?: string | null, path?: string | null) =>
    id === "a2" && path === "INBOX" ? saved(7) : saved(),
  );
  host.search.mockImplementation((id: string, path: string) =>
    id === "a2" ? err("offline") : ok(path === "INBOX" ? [message(3)] : []),
  );
  store.searchAll = true;
  await store.search("QA");
  expect(uids(store)).toEqual([3, 7]);
  expect(store.fromCache).toBe(true);
  store.dispose();
});

test("saved hits with every server refusing are not offline either (T-760)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  host.searchCached.mockReturnValue(saved(5));
  host.search.mockReturnValue(err("auth_failed"));
  await store.search("invoice");
  expect(uids(store)).toEqual([5]);
  expect(store.listState).toBe("ready");
  expect(store.fromCache).toBe(false);
  expect(store.offline).toBe(false);
  expect(store.listError).toBe("auth_failed");
  store.dispose();
});

// T-765: a draft taken up in the compose pane can still be deleted from the list.

async function draftOpenInCompose() {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(
    ok([folder("INBOX", "inbox"), folder("Drafts", "drafts"), folder("Trash", "trash")]),
  );
  const stored = message(5, { message_id: "<d1@example.com>", subject: "Plan" });
  host.messages.mockImplementation((_id: string, path: string) =>
    page(path === "Drafts" ? [stored] : []),
  );
  const store = new MailStore();
  await store.start();
  await store.select("a1", "Drafts");
  const row = store.rows[0]!;
  host.message.mockReturnValueOnce(
    ok({
      header: stored,
      reply_to: [],
      text: "Draft text",
      html: null,
      truncated: false,
      attachments: [],
      inline_images: [],
      invitations: [],
    }),
  );
  expect(await store.resumeDraft(row)).toBe(true);
  return { store, row };
}

test("the draft open in compose is what the list actions act on with nothing chosen (T-765)", async () => {
  const { store, row } = await draftOpenInCompose();
  store.clearSelection();
  expect(store.open).toBeNull();
  expect(store.actionRows().map((r) => r.key)).toEqual([row.key]);
  // With no draft being written, nothing is acted on.
  store.releaseCompose();
  expect(store.actionRows()).toEqual([]);
  store.dispose();
});

test("deleting the draft open in compose removes it on the server and closes the pane unsaved (T-765)", async () => {
  const { store, row } = await draftOpenInCompose();
  host.del.mockReturnValueOnce(ok(null));
  // An edit that was not stored yet: the delete wins, nothing is saved again.
  store.compose!.text = "Draft text, edited";
  store.compose!.edited();
  expect(await store.remove(store.actionRows())).toBe(true);
  expect(host.del).toHaveBeenCalledExactlyOnceWith("a1", "Drafts", [5], false);
  expect(store.rows.some((r) => r.key === row.key)).toBe(false);
  expect(store.compose).toBeNull();
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(host.saveDraft).not.toHaveBeenCalled();
  store.dispose();
});

test("a refused draft delete keeps the draft and its compose pane (T-765)", async () => {
  const { store, row } = await draftOpenInCompose();
  const compose = store.compose;
  host.del.mockReturnValueOnce(err("server_rejected"));
  expect(await store.remove([row])).toBe(false);
  expect(store.notice).toEqual({ action: "delete", error: "server_rejected" });
  expect(store.rows.some((r) => r.key === row.key)).toBe(true);
  expect(store.compose).toBe(compose);
  store.dispose();
});

test("deleting another message leaves the draft being written alone (T-765)", async () => {
  const { store } = await draftOpenInCompose();
  const compose = store.compose;
  const other = { key: "a1/INBOX/9", account: "a1", folder: "INBOX", message: message(9) };
  host.del.mockReturnValueOnce(ok(null));
  expect(await store.remove([other])).toBe(true);
  expect(store.compose).toBe(compose);
  store.dispose();
});

// T-777: a server search runs one folder at a time per account, is never
// "offline" for being slow, and stops on the desktop when it is left.

function oneAccountFourFolders() {
  host.accounts.mockReturnValue(ok([account("a1")]));
  host.folders.mockReturnValue(
    ok([
      folder("INBOX", "inbox"),
      folder("Sent", "sent"),
      folder("Archive", "archive"),
      folder("Work"),
    ]),
  );
  host.messages.mockImplementation(() => page([]));
}

test("a search of every folder reads one folder at a time per account (T-777)", async () => {
  oneAccountFourFolders();
  const store = new MailStore();
  await store.start();
  let inFlight = 0;
  let most = 0;
  host.search.mockImplementation(async () => {
    inFlight += 1;
    most = Math.max(most, inFlight);
    await new Promise((resolve) => setTimeout(resolve, 5));
    inFlight -= 1;
    return { status: "ok" as const, data: [] as MailMessageV1[] };
  });
  store.searchAll = true;
  await store.search("QA");
  expect(host.search).toHaveBeenCalledTimes(4);
  expect(most).toBe(1);
  // A search that finished has nothing left to stop.
  await store.select("a1", "INBOX");
  store.dispose();
  expect(host.searchStop).not.toHaveBeenCalled();
});

test("leaving a running search stops it on the desktop and sends no other folder (T-777)", async () => {
  oneAccountFourFolders();
  const store = new MailStore();
  await store.start();
  const pending: { answer?: () => void } = {};
  host.search.mockImplementation(
    () =>
      new Promise((resolve) => {
        pending.answer = () => resolve({ status: "error" as const, error: "busy" });
      }),
  );
  store.searchAll = true;
  const searching = store.search("QA");
  await vi.waitFor(() => expect(host.search).toHaveBeenCalledTimes(1));
  expect(host.searchStop).not.toHaveBeenCalled();
  await store.select("a1", "INBOX");
  expect(host.searchStop).toHaveBeenCalledTimes(1);
  expect(host.searchStop).toHaveBeenCalledWith("a1");
  // The desktop ends the stopped search busy; no further folder is sent.
  pending.answer?.();
  await searching;
  expect(host.search).toHaveBeenCalledTimes(1);
  expect(store.searching).toBe(false);
  expect(store.offline).toBe(false);
  store.dispose();
  expect(host.searchStop).toHaveBeenCalledTimes(1);
});

test("a new query stops the running search before its own server search (T-777)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  const order: string[] = [];
  host.searchStop.mockImplementation((account?: string) => {
    order.push(`stop:${account}`);
    return Promise.resolve({ status: "ok" as const, data: null });
  });
  host.search.mockImplementation((_id: string, _path: string, query: string) => {
    order.push(`search:${query}`);
    return query === "first" ? new Promise(() => {}) : ok([message(4)]);
  });
  const first = store.search("first");
  await vi.waitFor(() => expect(order).toContain("search:first"));
  await store.search("second");
  expect(order).toEqual(["search:first", "stop:a1", "search:second"]);
  expect(uids(store)).toEqual([4]);
  store.dispose();
  await first;
  expect(order).toEqual(["search:first", "stop:a1", "search:second"]);
});

test("disposing the store during a search stops it on the desktop (T-777)", async () => {
  oneAccountFourFolders();
  const store = new MailStore();
  await store.start();
  host.search.mockImplementation(() => new Promise(() => {}));
  store.searchAll = true;
  const searching = store.search("QA");
  await vi.waitFor(() => expect(host.search).toHaveBeenCalledTimes(1));
  store.dispose();
  await searching;
  expect(host.searchStop).toHaveBeenCalledWith("a1");
  expect(host.search).toHaveBeenCalledTimes(1);
});

test("a server search that times out keeps the saved hits and is not offline (T-777)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  host.searchCached.mockReturnValue(saved(5));
  host.search.mockReturnValue(err("timeout"));
  await store.search("invoice");
  expect(uids(store)).toEqual([5]);
  expect(store.listState).toBe("ready");
  expect(store.fromCache).toBe(false);
  expect(store.offline).toBe(false);
  expect(store.listError).toBe("timeout");
  store.dispose();
});

test("a slow server search is waited for longer than a list read (T-777)", async () => {
  twoAccounts();
  const store = new MailStore();
  await store.start();
  await store.select("a1", "INBOX");
  vi.useFakeTimers();
  host.search.mockImplementation(
    () =>
      new Promise((resolve) =>
        setTimeout(() => resolve({ status: "ok" as const, data: [message(8)] }), 60_000),
      ),
  );
  const searching = store.search("slow");
  await vi.advanceTimersByTimeAsync(61_000);
  await searching;
  expect(uids(store)).toEqual([8]);
  expect(store.listError).toBeNull();
  expect(store.offline).toBe(false);
  store.dispose();
  vi.useRealTimers();
});

// T-777: each folder's hits show as they arrive, below the rows already shown.

/** Holds every folder's search open until the test answers it, by folder path. */
function heldSearches() {
  const answers = new Map<string, (hits: MailMessageV1[]) => void>();
  host.search.mockImplementation(
    (_id: string, path: string) =>
      new Promise((resolve) => {
        answers.set(path, (hits) => resolve({ status: "ok" as const, data: hits }));
      }),
  );
  return answers;
}

test("each folder's hits show as they arrive, below the rows shown, while it says so (T-777)", async () => {
  oneAccountFourFolders();
  const store = new MailStore();
  await store.start();
  const answers = heldSearches();
  store.searchAll = true;
  const searching = store.search("QA");
  await vi.waitFor(() => expect(answers.has("INBOX")).toBe(true));
  expect(store.searchProgress).toEqual({ done: 0, total: 4 });
  expect(store.listState).toBe("loading");

  answers.get("INBOX")?.([message(3, { date: 30 })]);
  await vi.waitFor(() => expect(answers.has("Sent")).toBe(true));
  expect(store.threads.map((thread) => thread.key)).toEqual(["a1/INBOX/3"]);
  expect(store.listState).toBe("ready");
  expect(store.searchProgress).toEqual({ done: 1, total: 4 });

  // A newer hit from the next folder goes below: the row shown stays put.
  answers.get("Sent")?.([message(8, { date: 80 })]);
  await vi.waitFor(() => expect(answers.has("Archive")).toBe(true));
  expect(store.threads.map((thread) => thread.key)).toEqual(["a1/INBOX/3", "a1/Sent/8"]);

  answers.get("Archive")?.([]);
  await vi.waitFor(() => expect(answers.has("Work")).toBe(true));
  expect(store.searchProgress).toEqual({ done: 3, total: 4 });
  answers.get("Work")?.([message(1, { date: 10 })]);
  await searching;
  // The end sorts nothing again, and says it is done.
  expect(store.threads.map((thread) => thread.key)).toEqual([
    "a1/INBOX/3",
    "a1/Sent/8",
    "a1/Work/1",
  ]);
  expect(store.searchProgress).toBeNull();
  expect(store.listError).toBeNull();
  expect(store.offline).toBe(false);
  store.dispose();
});

test("a search left while a folder is out adds nothing when it answers (T-777)", async () => {
  oneAccountFourFolders();
  const store = new MailStore();
  await store.start();
  const answers = heldSearches();
  store.searchAll = true;
  const searching = store.search("QA");
  await vi.waitFor(() => expect(answers.has("INBOX")).toBe(true));
  await store.select("a1", "INBOX");
  expect(store.searchProgress).toBeNull();
  answers.get("INBOX")?.([message(42)]);
  await searching;
  expect(store.rows.some((row) => row.message.uid === 42)).toBe(false);
  expect(host.search).toHaveBeenCalledTimes(1);
  expect(store.searchProgress).toBeNull();
  store.dispose();
});

test("a folder that fails keeps its saved hits in place while the others add theirs (T-777)", async () => {
  oneAccountFourFolders();
  const store = new MailStore();
  await store.start();
  host.searchCached.mockImplementation((_id?: string | null, path?: string | null) =>
    path === "INBOX" ? saved(5) : saved(),
  );
  host.search.mockImplementation((_id: string, path: string) =>
    path === "INBOX" ? err("timeout") : ok(path === "Work" ? [message(9)] : []),
  );
  store.searchAll = true;
  await store.search("QA");
  expect(store.threads.map((thread) => thread.key)).toEqual(["a1/INBOX/5", "a1/Work/9"]);
  expect(store.listState).toBe("ready");
  expect(store.listError).toBe("timeout");
  expect(store.offline).toBe(false);
  expect(store.searchProgress).toBeNull();
  store.dispose();
});

test("a saved search the AI added shows, and the next change keeps it", async () => {
  const mine = { id: "s-1", name: "Mine", query: "a", filter: "all", everywhere: false };
  const theirs = { id: "ai-1", name: "Theirs", query: "b", filter: "all", everywhere: false };
  host.searches.mockResolvedValue({ status: "ok", data: [mine] });
  host.setSearches.mockResolvedValue({ status: "ok", data: null });
  host.accounts.mockResolvedValue({ status: "ok", data: [] });
  const store = new MailStore();
  await store.start();
  await vi.waitFor(() => expect(store.savedSearches).toHaveLength(1));
  host.searches.mockResolvedValue({ status: "ok", data: [mine, theirs] });
  host.listsChanged!({ payload: { list: "searches" } });
  await vi.waitFor(() => expect(store.savedSearches).toHaveLength(2));
  await store.removeSavedSearch("s-1");
  expect(host.setSearches).toHaveBeenCalledExactlyOnceWith([theirs]);
  store.dispose();
});
