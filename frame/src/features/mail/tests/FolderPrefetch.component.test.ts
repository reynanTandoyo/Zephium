import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { remembered } from "$domain/remembered";
import { MailStore } from "$domain/mail";
import type { MailFolderV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import FolderTree from "../components/FolderTree.svelte";
import { account, folders, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({ messages: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ mailMessages: native.messages });
});

afterEach(async () => {
  remembered.remove("zephium.mail.folders.v1");
  remembered.remove("zephium.mail.labels.v1");
  native.messages.mockReset();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

/** A user folder: it sits under the Labels group, which the tests open first. */
const userFolder = (path: string): MailFolderV1 => ({
  path,
  name: path,
  delimiter: "/",
  role: "other",
  unread: 0,
  total: 4,
  selectable: true,
  counts_known: true,
});

/** The tree over a real store that holds the account's folders and no network. */
function storeWith(): MailStore {
  const store = new MailStore();
  store.accounts = [account];
  store.folders = { [account.id]: [...folders, userFolder("Projects"), userFolder("Clients")] };
  store.selection = { account: account.id, folder: "INBOX" };
  return store;
}

const folderEl = (label: string) =>
  [...document.querySelectorAll<HTMLElement>("nav button.folder")].find(
    (el) => el.querySelector(".name")?.textContent?.trim() === label,
  )!;
const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const enter = (el: HTMLElement) => el.dispatchEvent(new PointerEvent("pointerenter"));
const leave = (el: HTMLElement) => el.dispatchEvent(new PointerEvent("pointerleave"));
/** The background reads of one folder: the store's first-page read, which the list also uses. */
const readsOf = (folder: string) => native.messages.mock.calls.filter((call) => call[1] === folder);

const rect = (el: Element | null) => {
  if (!el) return null;
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};
/** The tree and every folder row in it: none of them may move while a folder is rested on. */
function treeRects() {
  return {
    tree: rect(document.querySelector("nav")),
    rows: [...document.querySelectorAll<HTMLElement>("nav button.folder")].map(rect),
  };
}

/** Renders the tree with the Labels group open, so the user folders are on screen. */
async function openTree() {
  native.messages.mockResolvedValue(pageOf([]));
  render(FolderTree, { store: storeWith(), ondropmessages: vi.fn() });
  await page.getByRole("button", { name: m.mail_labels_group() }).click();
  await expect.element(page.getByRole("button", { name: "Projects", exact: true })).toBeVisible();
}

test("a folder the pointer rests on for 250 ms is read once in the background", async () => {
  await openTree();
  enter(folderEl(m.mail_folder_sent()));
  await pause(300);
  expect(readsOf("Sent")).toHaveLength(1);
  expect(readsOf("Sent")[0]!.slice(0, 2)).toEqual([account.id, "Sent"]);

  // Resting on it again within the minute reads nothing more: the store kept the first read.
  leave(folderEl(m.mail_folder_sent()));
  enter(folderEl(m.mail_folder_sent()));
  await pause(300);
  expect(readsOf("Sent")).toHaveLength(1);
});

test("a short pass over a folder reads nothing", async () => {
  await openTree();
  enter(folderEl(m.mail_folder_sent()));
  await pause(100);
  leave(folderEl(m.mail_folder_sent()));
  await pause(300);
  expect(readsOf("Sent")).toHaveLength(0);
});

test("moving quickly across five folders reads none of them", async () => {
  await openTree();
  const labels = [
    m.mail_folder_sent(),
    m.mail_folder_archive(),
    m.mail_folder_trash(),
    "Projects",
    "Clients",
  ];
  for (const label of labels) {
    enter(folderEl(label));
    await pause(60);
    leave(folderEl(label));
  }
  await pause(300);
  for (const label of labels) expect(readsOf(label), label).toHaveLength(0);
});

test("resting on a folder keeps the tree and every row where they were", async () => {
  await openTree();
  const before = treeRects();
  enter(folderEl(m.mail_folder_sent()));
  await pause(300);
  expect(treeRects()).toEqual(before);
  leave(folderEl(m.mail_folder_sent()));
  expect(treeRects()).toEqual(before);
});

/** Resting in one interface language: the tree keeps its rectangles and its labels stay in their boxes. */
async function checkRest(language: "de" | "ru") {
  await applyLanguage(language);
  await openTree();
  const before = treeRects();
  enter(folderEl(m.mail_folder_sent()));
  await pause(300);
  expect(treeRects()).toEqual(before);
  for (const name of document.querySelectorAll<HTMLElement>("nav button.folder .name")) {
    // A long label is cut with an ellipsis inside its row, never past the tree.
    expect(name.scrollWidth).toBeLessThanOrEqual(name.clientWidth + 1);
  }
  expect(readsOf("Sent")).toHaveLength(1);
}

test("resting on a folder keeps the tree still with long German labels", async () => {
  await checkRest("de");
});

test("resting on a folder keeps the tree still with long Russian labels", async () => {
  await checkRest("ru");
});

/** Resting in one theme: the tree keeps its rectangles and the read still happens. */
async function checkRestTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  await openTree();
  const before = treeRects();
  enter(folderEl(m.mail_folder_sent()));
  await pause(300);
  expect(treeRects()).toEqual(before);
  expect(readsOf("Sent")).toHaveLength(1);
}

test("resting on a folder keeps the tree still in light theme", async () => {
  await checkRestTheme("light");
});

test("resting on a folder keeps the tree still in dark theme", async () => {
  await checkRestTheme("dark");
});

test("keyboard focus on a folder reads nothing and leaves the focus visible on it", async () => {
  await openTree();
  const sent = folderEl(m.mail_folder_sent());
  sent.focus();
  await pause(300);
  expect(readsOf("Sent")).toHaveLength(0);
  // Focus alone starts no background read; the folder keeps the focus ring it had.
  expect(document.activeElement).toBe(sent);
});
