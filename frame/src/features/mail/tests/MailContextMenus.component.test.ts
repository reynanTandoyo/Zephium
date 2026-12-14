import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { remembered } from "$domain/remembered";
import { disposeAllMailStores } from "$domain/mail";
import { askRequest } from "$domain/ai";
import type { MailFolderV1, WorkAiAppV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { aiApp } from "$shared/testing/work-models";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

// The Ask AI rows follow the installed AI apps; the tab's profile is a regular one.
const aiState = vi.hoisted(() => ({
  apps: [] as WorkAiAppV1[],
  settings: {} as Record<string, string>,
  openTool: vi.fn(),
}));
vi.mock("$session/tools.svelte", () => ({ open: aiState.openTool }));

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  move: vi.fn(),
  copy: vi.fn(),
  del: vi.fn(),
  source: vi.fn(),
  exportEml: vi.fn(),
  watch: vi.fn(),
  markRead: vi.fn(),
  sync: vi.fn(),
  removeAccount: vi.fn(),
  updateAccount: vi.fn(),
  create: vi.fn(),
  rename: vi.fn(),
  impact: vi.fn(),
  deleteFolder: vi.fn(),
  empty: vi.fn(),
  rules: vi.fn(),
  framePrint: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailMove: native.move,
    mailCopy: native.copy,
    mailDelete: native.del,
    mailSource: native.source,
    mailExportEml: native.exportEml,
    mailWatch: native.watch,
    mailMarkFolderRead: native.markRead,
    mailSync: native.sync,
    mailRemoveAccount: native.removeAccount,
    mailUpdateAccount: native.updateAccount,
    mailCreateFolder: native.create,
    mailRenameFolder: native.rename,
    mailFolderDeleteImpact: native.impact,
    mailDeleteFolder: native.deleteFolder,
    mailEmptyFolder: native.empty,
    mailRules: native.rules,
    framePrint: native.framePrint,
    workAiApps: async () => ({ apps: aiState.apps }),
    settingGet: async (key: string) => aiState.settings[key] ?? null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
  } as never);
});

afterEach(async () => {
  disposeAllMailStores();
  remembered.remove("zephium.mail.folders.v1");
  remembered.remove("zephium.mail.labels.v1");
  for (const mock of Object.values(native)) mock.mockReset();
  aiState.apps = [];
  aiState.settings = {};
  aiState.openTool.mockClear();
  askRequest.clear();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
  vi.restoreAllMocks();
});

function withMail(...messages: ReturnType<typeof message>[]) {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf(messages));
  native.setFlags.mockResolvedValue(ok(null));
  native.move.mockResolvedValue(ok(null));
  native.copy.mockResolvedValue(ok(null));
  native.del.mockResolvedValue(ok(null));
}

const rows = () => [...document.querySelectorAll<HTMLElement>("button.row")];
/** The row of message `uid`, found by its subject: rows leave the list when they are moved. */
const rowEl = (uid: number) =>
  rows().find((row) => row.querySelector(".subject")?.textContent?.trim() === `Subject ${uid}`)!;
const chosenSubjects = () =>
  [...document.querySelectorAll<HTMLElement>('li[aria-selected="true"] .subject')].map(
    (el) => el.getAttribute("aria-label") || el.textContent?.trim(),
  );
// The menu is named in the interface language, so the name is read when it is asked for.
const menu = () => page.getByRole("menu", { name: m.mail_actions() });
const item = (name: string) => page.getByRole("menuitem", { name, exact: true });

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

/** Where the frame's containers and the rows sit: none of this may move when a menu opens or closes. */
function frameRects() {
  return {
    side: rect(document.querySelector(".side")),
    listcol: rect(document.querySelector(".listcol")),
    listHead: rect(document.querySelector(".list-head")),
    bar: rect(document.querySelector(".bar")),
    detail: rect(document.querySelector(".detail")),
    rows: rows().map(rect),
  };
}

/** A right click on a row: a real press focuses the row first, then the menu opens at the pointer. */
function rightClick(el: HTMLElement) {
  el.focus();
  el.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 220,
      clientY: 180,
      detail: 1,
    }),
  );
}

async function openMenuOn(uid: number) {
  rightClick(rowEl(uid));
  await expect.element(menu()).toBeVisible();
}

test("a right click on a row chooses only that row and opens the message menu, and nothing moves", async () => {
  withMail(message(1), message(2), message(3));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 3\b/u })).toBeVisible();
  const before = frameRects();

  await openMenuOn(2);
  expect(chosenSubjects()).toEqual(["Subject 2"]);
  expect(document.querySelectorAll(".ui-menu-actions .ui-menu-action")).toHaveLength(5);
  expect(frameRects()).toEqual(before);

  await userEvent.keyboard("{Escape}");
  await expect.element(menu()).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
  // Closing returns focus to the row that opened it.
  expect(document.activeElement).toBe(rowEl(2));
});

test("the Menu key and Shift+F10 open the menu from a focused row", async () => {
  withMail(message(1), message(2));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 2\b/u })).toBeVisible();

  rowEl(2).focus();
  rowEl(2).dispatchEvent(
    new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true }),
  );
  await expect.element(menu()).toBeVisible();
  expect(chosenSubjects()).toEqual(["Subject 2"]);
  await userEvent.keyboard("{Escape}");
  await expect.element(menu()).not.toBeInTheDocument();
  expect(document.activeElement).toBe(rowEl(2));

  rowEl(1).focus();
  rowEl(1).dispatchEvent(
    new KeyboardEvent("keydown", { key: "ContextMenu", bubbles: true, cancelable: true }),
  );
  await expect.element(menu()).toBeVisible();
  expect(chosenSubjects()).toEqual(["Subject 1"]);
});

test("Mark as unread and Flag send the change for the chosen message", async () => {
  withMail(message(1), message(2));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Mark as unread").click();
  await vi.waitFor(() =>
    expect(native.setFlags).toHaveBeenCalledWith("acc-1", "INBOX", [1], "seen", false),
  );

  await openMenuOn(1);
  await item("Flag").click();
  await vi.waitFor(() =>
    expect(native.setFlags).toHaveBeenCalledWith("acc-1", "INBOX", [1], "flagged", true),
  );
  expect(native.setFlags).toHaveBeenCalledTimes(2);
});

test("Archive and Delete act on the chosen message through the same calls as the toolbar", async () => {
  withMail(message(1), message(2));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Archive").click();
  await vi.waitFor(() => expect(native.move).toHaveBeenCalledTimes(1));
  expect(native.move).toHaveBeenCalledWith("acc-1", "INBOX", [1], "Archive");

  await openMenuOn(2);
  await item("Delete").click();
  await vi.waitFor(() => expect(native.del).toHaveBeenCalledTimes(1));
  expect(native.del).toHaveBeenCalledWith("acc-1", "INBOX", [2], false);
});

test("Move to and Copy to open the account's folders as submenus and send the message there", async () => {
  withMail(message(1), message(2));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 2\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Move to…").click();
  // The folder the message is in is not offered as a target; Sent is.
  await expect.element(item("Inbox")).not.toBeInTheDocument();
  await item("Sent").click();
  await vi.waitFor(() => expect(native.move).toHaveBeenCalledTimes(1));
  expect(native.move).toHaveBeenCalledWith("acc-1", "INBOX", [1], "Sent");

  await openMenuOn(2);
  await item("Copy to").click();
  // "Sent" is only in the submenu; "Archive" would also match the menu's own entry.
  await item("Sent").click();
  await vi.waitFor(() => expect(native.copy).toHaveBeenCalledTimes(1));
  expect(native.copy).toHaveBeenCalledWith("acc-1", "INBOX", [2], "Sent");
});

test("with several conversations chosen, a menu action applies to every chosen message", async () => {
  withMail(message(1), message(2), message(3));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 3\b/u })).toBeVisible();

  await page.getByRole("button", { name: /Subject 1\b/u }).click({ modifiers: ["Control"] });
  await page.getByRole("button", { name: /Subject 3\b/u }).click({ modifiers: ["Control"] });
  expect(chosenSubjects()).toEqual(["Subject 1", "Subject 3"]);

  // Right-clicking a chosen row keeps the choice; the menu applies to both.
  await openMenuOn(3);
  expect(chosenSubjects()).toEqual(["Subject 1", "Subject 3"]);
  await item("Delete").click();
  await vi.waitFor(() => expect(native.del).toHaveBeenCalledTimes(1));
  expect(native.del).toHaveBeenCalledWith("acc-1", "INBOX", [1, 3], false);
});

test("Copy sender address writes the address to the clipboard and says so", async () => {
  withMail(message(1));
  const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Copy sender address").click();
  expect(writeText).toHaveBeenCalledWith("ann@example.org");
  await expect.element(page.getByText("Copied", { exact: true })).toBeVisible();
});

test("View source shows the message read-only with a copy button, and Escape closes it", async () => {
  withMail(message(1));
  native.source.mockResolvedValue(
    ok({ text: "From: ann@example.org\nSubject: Subject 1\n\nHello", truncated: true }),
  );
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("View source").click();
  expect(native.source).toHaveBeenCalledWith("acc-1", "INBOX", 1);
  const dialog = page.getByRole("dialog", { name: "View source" });
  await expect.element(dialog).toBeVisible();
  await expect.element(page.getByText("Subject: Subject 1")).toBeVisible();
  await expect
    .element(page.getByText("This message was cut because it is very large."))
    .toBeVisible();
  // Focus starts on the dialog's own close button and stays inside it.
  await expect.element(page.getByRole("button", { name: "Close", exact: true })).toHaveFocus();

  await userEvent.keyboard("{Escape}");
  await expect.element(dialog).not.toBeInTheDocument();
  expect(document.activeElement).toBe(rowEl(1));
});

test("Print opens the message and asks the native host to print only its copy, without controls, until the dialog closes", async () => {
  withMail(message(1));
  native.message.mockResolvedValue(ok(body(message(1), { text: "Print me" })));
  let printed = "";
  let buttons = -1;
  let marked = false;
  // The page's own window.print() is locked in every privileged WebView
  // (T-740): printing must go through the native command, never through it.
  const pagePrint = vi.spyOn(window, "print");
  native.framePrint.mockImplementation(async () => {
    const copy = document.querySelector("[data-mail-print]");
    printed = copy?.textContent ?? "";
    buttons = copy?.querySelectorAll("button").length ?? -1;
    marked = document.documentElement.dataset.mailPrinting !== undefined;
    return true;
  });
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Print…").click();
  await vi.waitFor(() => expect(native.framePrint).toHaveBeenCalledOnce());
  expect(pagePrint).not.toHaveBeenCalled();
  expect(printed).toContain("Subject 1");
  expect(printed).toContain("Print me");
  expect(buttons).toBe(0);
  expect(marked).toBe(true);
  // The copy stays only while the dialog is open.
  await Promise.resolve();
  expect(document.querySelector("[data-mail-print]")).not.toBeNull();
  window.dispatchEvent(new Event("afterprint"));
  expect(document.querySelector("[data-mail-print]")).toBeNull();
  expect(document.documentElement.dataset.mailPrinting).toBeUndefined();
});

test("Print leaves nothing behind when the native host cannot open the dialog", async () => {
  withMail(message(1));
  native.message.mockResolvedValue(ok(body(message(1), { text: "Print me" })));
  native.framePrint.mockResolvedValue(false);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Print…").click();
  await vi.waitFor(() => expect(native.framePrint).toHaveBeenCalledOnce());
  await vi.waitFor(() => expect(document.querySelector("[data-mail-print]")).toBeNull());
  expect(document.documentElement.dataset.mailPrinting).toBeUndefined();
});

test("Save as .eml hands the message to the native save dialog and says when it is saved", async () => {
  withMail(message(1));
  native.exportEml.mockResolvedValue(ok("saved"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await openMenuOn(1);
  await item("Save as .eml…").click();
  expect(native.exportEml).toHaveBeenCalledExactlyOnceWith("acc-1", "INBOX", 1, "Subject 1");
  await expect.element(page.getByText("Message saved")).toBeVisible();
});

test("Reply opens the message and a reply draft, and sends nothing", async () => {
  const second = message(2);
  withMail(message(1), second);
  native.message.mockResolvedValue(ok(body(second, { text: "Second body" })));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 2\b/u })).toBeVisible();

  await openMenuOn(2);
  await item("Reply").click();
  expect(native.message).toHaveBeenCalledWith("acc-1", "INBOX", 2);
  await expect
    .element(page.getByLabelText("Subject", { exact: true }))
    .toHaveValue("Re: Subject 2");
});

/** Long labels in one language: every item fits its box, the menu stays inside the window, the frame stays still. */
async function checkLongLabels(language: "de" | "ru") {
  withMail(message(1), message(2));
  await applyLanguage(language);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const before = frameRects();

  await openMenuOn(1);
  expect(frameRects()).toEqual(before);
  const entries = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  expect(entries.length).toBeGreaterThan(0);
  for (const entry of entries) {
    // A label that is too long is cut with an ellipsis inside the item, never past the menu.
    expect(entry.scrollWidth).toBeLessThanOrEqual(entry.clientWidth + 1);
  }
  const box = rect(document.querySelector('[role="menu"]'));
  expect(box && box.x + box.width).toBeLessThanOrEqual(window.innerWidth);

  await userEvent.keyboard("{Escape}");
  await expect.element(menu()).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
}

test("the menu keeps the frame still and fits long German labels", async () => {
  await checkLongLabels("de");
});

test("the menu keeps the frame still and fits long Russian labels", async () => {
  await checkLongLabels("ru");
});

/** The menu in one theme: it opens, has its own surface, and the frame does not move. */
async function checkTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  withMail(message(1));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const before = frameRects();
  await openMenuOn(1);
  expect(frameRects()).toEqual(before);
  const surface = getComputedStyle(document.querySelector('[role="menu"]')!).backgroundColor;
  expect(surface).not.toBe("rgba(0, 0, 0, 0)");
  await userEvent.keyboard("{Escape}");
  await expect.element(menu()).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
}

test("the message menu opens in light theme and keeps the frame still", async () => {
  await checkTheme("light");
});

test("the message menu opens in dark theme and keeps the frame still", async () => {
  await checkTheme("dark");
});

// Folder menu (T-365) -------------------------------------------------------

/** A user folder: it sits under the Labels group, which the tests open first. */
const userFolder = (path: string, over: Partial<MailFolderV1> = {}): MailFolderV1 => ({
  path,
  name: path,
  delimiter: "/",
  role: "other",
  unread: 0,
  total: 4,
  selectable: true,
  counts_known: true,
  ...over,
});

/** The account's folders: the four system ones from the fixtures, then these. */
function withFolderTree(...extra: MailFolderV1[]) {
  native.folders.mockResolvedValue(ok([...folders, ...extra]));
}

const folderEl = (name: string) =>
  [...document.querySelectorAll<HTMLElement>("nav button.folder")].find(
    (el) => el.querySelector(".name")?.textContent?.trim() === name,
  )!;
const folderMenu = (name: string) => page.getByRole("menu", { name });
const menuLabels = () =>
  [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].map(
    (el) => el.getAttribute("aria-label") || el.textContent?.trim(),
  );
const openLabels = () => page.getByRole("button", { name: m.mail_labels_group() }).click();
const promptField = () => page.getByLabelText(m.mail_folder_prompt_name(), { exact: true });

test("a user folder's menu offers the folder actions; a system folder's menu leaves out rename, move and delete", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();

  rightClick(folderEl("Projects"));
  await expect.element(folderMenu("Projects")).toBeVisible();
  expect(menuLabels()).toEqual([
    "Mark all as read",
    "Check for new mail",
    "New folder",
    "Rename",
    "New subfolder",
    "Move",
    "Delete folder",
  ]);
  await userEvent.keyboard("{Escape}");
  await expect.element(folderMenu("Projects")).not.toBeInTheDocument();

  rightClick(folderEl("Inbox"));
  await expect.element(folderMenu("Inbox")).toBeVisible();
  expect(menuLabels()).toEqual([
    "Mark all as read",
    "Check for new mail",
    "New folder",
    "New subfolder",
  ]);
  await userEvent.keyboard("{Escape}");

  rightClick(folderEl("Trash"));
  await expect.element(folderMenu("Trash")).toBeVisible();
  expect(menuLabels()).toEqual([
    "Mark all as read",
    "Check for new mail",
    "New folder",
    "New subfolder",
    "Empty Trash",
  ]);
});

test("every system folder is protected: no rename, move or delete for Sent, Drafts, Junk, Archive (All Mail) or Trash", async () => {
  withMail(message(1));
  const drafts: MailFolderV1 = { ...folders[1]!, path: "Drafts", name: "Drafts", role: "drafts" };
  const junk: MailFolderV1 = { ...folders[1]!, path: "Junk", name: "Junk", role: "junk" };
  withFolderTree(drafts, junk);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  const common = ["Mark all as read", "Check for new mail", "New folder", "New subfolder"];
  const cases: [string, string[]][] = [
    ["Sent", common],
    ["Drafts", common],
    ["Junk", [...common, "Empty Junk"]],
    ["Archive", common],
    ["Trash", [...common, "Empty Trash"]],
  ];
  for (const [label, expected] of cases) {
    rightClick(folderEl(label));
    await expect.element(folderMenu(label)).toBeVisible();
    expect(menuLabels(), label).toEqual(expected);
    await userEvent.keyboard("{Escape}");
    await expect.element(folderMenu(label)).not.toBeInTheDocument();
  }
});

test("Mark all as read marks the folder, and Check for new mail asks the server for fresh folders", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects", { unread: 3 }));
  native.markRead.mockResolvedValue(ok(3));
  native.sync.mockResolvedValue(ok(folders));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();

  rightClick(folderEl("Projects"));
  await item("Mark all as read").click();
  await vi.waitFor(() => expect(native.markRead).toHaveBeenCalledWith("acc-1", "Projects"));

  // The refresh entry is the store's sync: a fresh folder read for every account.
  rightClick(folderEl("Projects"));
  await item("Check for new mail").click();
  await vi.waitFor(() => expect(native.sync).toHaveBeenCalledWith("acc-1"));
});

test("New folder creates at the top, New subfolder under the folder, each after a name is typed", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  native.create.mockResolvedValue(ok("Projects/Invoices"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();

  rightClick(folderEl("Projects"));
  await item("New subfolder").click();
  await expect.element(page.getByRole("dialog")).toBeVisible();
  // The prompt floats over the list: the frame does not move while it is open.
  const before = frameRects();
  await promptField().fill("Invoices");
  await page.getByRole("button", { name: m.mail_folder_prompt_create(), exact: true }).click();
  expect(native.create).toHaveBeenCalledWith("acc-1", "Projects", "Invoices");
  await expect.element(page.getByRole("dialog")).not.toBeInTheDocument();
  expect(frameRects().side).toEqual(before.side);

  native.create.mockResolvedValue(ok("Trips"));
  rightClick(folderEl("Inbox"));
  await item("New folder").click();
  await promptField().fill("Trips");
  await page.getByRole("button", { name: m.mail_folder_prompt_create(), exact: true }).click();
  await vi.waitFor(() => expect(native.create).toHaveBeenCalledTimes(2));
  expect(native.create).toHaveBeenLastCalledWith("acc-1", null, "Trips");
});

test("Rename offers the current name and renames the folder in place", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  native.rename.mockResolvedValue(ok("Clients"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();

  rightClick(folderEl("Projects"));
  await item("Rename").click();
  await expect.element(promptField()).toHaveValue("Projects");
  await promptField().fill("Clients");
  await page.getByRole("button", { name: m.mail_menu_rename(), exact: true }).click();
  expect(native.rename).toHaveBeenCalledWith("acc-1", "Projects", null, "Clients");
});

test("Move to lists the user folders and the top level, and a folder is not offered under itself", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects"), userFolder("Clients"));
  native.rename.mockResolvedValue(ok("Clients/Projects"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();

  rightClick(folderEl("Projects"));
  await item("Move").click();
  await expect.element(item("Top level")).toBeVisible();
  expect(menuLabels()).toContain("Clients");
  expect(menuLabels()).not.toContain("Projects");
  await item("Clients").click();
  await vi.waitFor(() => expect(native.rename).toHaveBeenCalledTimes(1));
  expect(native.rename).toHaveBeenCalledWith("acc-1", "Projects", "Clients", "Projects");
});

test("Delete folder names the messages and subfolders it removes, and deletes only after a yes", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  native.impact.mockResolvedValue(ok({ messages: 4, subfolders: 1 }));
  native.deleteFolder.mockResolvedValue(ok(null));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();

  rightClick(folderEl("Projects"));
  await item("Delete folder").click();
  await expect
    .element(
      page.getByText(
        'Delete "Projects"? Its 4 messages and 1 subfolders are deleted too. This cannot be undone.',
        { exact: true },
      ),
    )
    .toBeVisible();
  await page.getByRole("button", { name: m.mail_folder_prompt_cancel(), exact: true }).click();
  expect(native.deleteFolder).not.toHaveBeenCalled();

  rightClick(folderEl("Projects"));
  await item("Delete folder").click();
  await page.getByRole("button", { name: m.mail_menu_delete_folder(), exact: true }).click();
  await vi.waitFor(() => expect(native.deleteFolder).toHaveBeenCalledTimes(1));
  expect(native.deleteFolder).toHaveBeenCalledWith("acc-1", "Projects", true);
});

test("Empty Trash names the count and empties the folder only after a yes", async () => {
  withMail(message(1));
  native.folders.mockResolvedValue(ok([...folders.slice(0, 3), { ...folders[3]!, total: 4 }]));
  native.empty.mockResolvedValue(ok(4));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(folderEl("Trash"));
  await item("Empty Trash").click();
  await expect
    .element(
      page.getByText('Permanently delete all 4 messages in "Trash"? This cannot be undone.', {
        exact: true,
      }),
    )
    .toBeVisible();
  await page.getByRole("button", { name: m.mail_menu_empty_trash(), exact: true }).click();
  await vi.waitFor(() => expect(native.empty).toHaveBeenCalledTimes(1));
  expect(native.empty).toHaveBeenCalledWith("acc-1", "Trash", 4);
});

test("the folder menu opens from the keyboard, keeps the frame still, and gives focus back to the folder", async () => {
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();
  const before = frameRects();

  folderEl("Projects").focus();
  folderEl("Projects").dispatchEvent(
    new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true }),
  );
  await expect.element(folderMenu("Projects")).toBeVisible();
  expect(frameRects()).toEqual(before);

  await userEvent.keyboard("{Escape}");
  await expect.element(folderMenu("Projects")).not.toBeInTheDocument();
  expect(document.activeElement).toBe(folderEl("Projects"));
  expect(frameRects()).toEqual(before);
});

/** The folder menu in one interface language: every label fits, the menu stays in the window, the frame does not move. */
async function checkFolderLocale(language: "de" | "ru") {
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  await applyLanguage(language);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();
  const before = frameRects();

  rightClick(folderEl("Projects"));
  await expect.element(page.getByRole("menu")).toBeVisible();
  expect(frameRects()).toEqual(before);
  const entries = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  expect(entries.length).toBeGreaterThan(0);
  for (const entry of entries) {
    expect(entry.scrollWidth).toBeLessThanOrEqual(entry.clientWidth + 1);
  }
  const box = rect(document.querySelector('[role="menu"]'));
  expect(box && box.x + box.width).toBeLessThanOrEqual(window.innerWidth);

  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
}

test("the folder menu fits long German labels and keeps the frame still", async () => {
  await checkFolderLocale("de");
});

test("the folder menu fits long Russian labels and keeps the frame still", async () => {
  await checkFolderLocale("ru");
});

/** The folder menu in one theme: it opens with its own surface and the frame does not move. */
async function checkFolderTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  withMail(message(1));
  withFolderTree(userFolder("Projects"));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openLabels();
  const before = frameRects();
  rightClick(folderEl("Projects"));
  await expect.element(page.getByRole("menu")).toBeVisible();
  expect(frameRects()).toEqual(before);
  const surface = getComputedStyle(document.querySelector('[role="menu"]')!).backgroundColor;
  expect(surface).not.toBe("rgba(0, 0, 0, 0)");
  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
}

test("the folder menu opens in light theme and keeps the frame still", async () => {
  await checkFolderTheme("light");
});

test("the folder menu opens in dark theme and keeps the frame still", async () => {
  await checkFolderTheme("dark");
});

// Account menu (T-366) ------------------------------------------------------

const accountHeader = () => document.querySelector<HTMLElement>(".account-toggle")!;
const accountMenu = (name: string) => page.getByRole("menu", { name });

test("the account menu offers rename, colour, refresh, collapse, settings and removal", async () => {
  withMail(message(1));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(accountHeader());
  await expect.element(accountMenu("Work")).toBeVisible();
  // Quick actions on top; DEC-046 puts rename and colour first in the list.
  expect(menuLabels()).toEqual([
    "Check for new mail",
    "Account settings",
    "Rename account",
    "Account colour",
    "Collapse Work",
    "Filter rules",
    "Remove account",
  ]);
  await userEvent.keyboard("{Escape}");
  await expect.element(accountMenu("Work")).not.toBeInTheDocument();
});

test("Account colour offers the named palette and saves the chosen swatch (T-915)", async () => {
  withMail(message(1));
  native.updateAccount.mockImplementation(async (update: { colour: string }) =>
    ok({ ...account, colour: update.colour }),
  );
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(accountHeader());
  await item("Account colour").click();
  const swatches = page.getByRole("group", { name: "Account colour" });
  await expect.element(swatches.getByRole("button", { name: "Tomato", exact: true })).toBeVisible();
  await expect.element(page.getByRole("button", { name: "Custom colour…" })).toBeVisible();
  await swatches.getByRole("button", { name: "Sage", exact: true }).click();
  await vi.waitFor(() =>
    expect(native.updateAccount).toHaveBeenCalledWith(
      expect.objectContaining({ id: account.id, colour: "#33b679" }),
    ),
  );
});

test("Collapse hides the account's folders, Expand shows them again, and the header keeps its place", async () => {
  withMail(message(1));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const header = accountHeader();
  const before = rect(header);

  rightClick(header);
  await item("Collapse Work").click();
  await expect
    .element(page.getByRole("button", { name: "Expand Work", exact: true }))
    .toBeVisible();
  expect(header.getAttribute("aria-expanded")).toBe("false");
  expect((folderEl("Inbox").parentElement as HTMLElement).hidden).toBe(true);
  expect(rect(header)).toEqual(before);

  rightClick(header);
  await item("Expand Work").click();
  await expect
    .element(page.getByRole("button", { name: "Collapse Work", exact: true }))
    .toBeVisible();
  expect((folderEl("Inbox").parentElement as HTMLElement).hidden).toBe(false);
  expect(rect(header)).toEqual(before);
});

test("Account settings opens Settings > Accounts from the menu", async () => {
  withMail(message(1));
  const onopenaccounts = vi.fn();
  render(MailPage, { onopenaccounts });
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(accountHeader());
  await item("Account settings").click();
  expect(onopenaccounts).toHaveBeenCalledTimes(1);
});

test("Filter rules opens that account's rules over the reading pane; Close returns", async () => {
  withMail(message(1));
  native.rules.mockResolvedValue(
    ok([{ field: "from", contains: "boss", action: "flag", folder: null }]),
  );
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(accountHeader());
  await item("Filter rules").click();
  const sheet = page.getByRole("dialog", { name: "Filter rules" });
  await expect.element(sheet).toBeVisible();
  await expect.element(sheet.getByLabelText("Text to look for")).toHaveValue("boss");
  expect(native.rules).toHaveBeenCalledWith("acc-1");
  await sheet.getByRole("button", { name: "Close" }).click();
  await expect.element(sheet).not.toBeInTheDocument();
});

test("the Filter rules button beside Add account opens the rules too, and Escape closes them", async () => {
  withMail(message(1));
  native.rules.mockResolvedValue(ok([]));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  await page.getByRole("button", { name: "Filter rules" }).click();
  const sheet = page.getByRole("dialog", { name: "Filter rules" });
  await expect.element(sheet.getByText("No rules yet.")).toBeVisible();
  expect(native.rules).toHaveBeenCalledWith("acc-1");
  await userEvent.keyboard("{Escape}");
  await expect.element(sheet).not.toBeInTheDocument();
});

test("Check for new mail reads the account's folders from the server", async () => {
  withMail(message(1));
  native.sync.mockResolvedValue(ok(folders));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(accountHeader());
  await item("Check for new mail").click();
  await vi.waitFor(() => expect(native.sync).toHaveBeenCalledWith("acc-1"));
});

test("Remove account asks first and removes only after a yes; the setup comes back with no account left", async () => {
  withMail(message(1));
  native.removeAccount.mockResolvedValue(ok(null));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();

  rightClick(accountHeader());
  await item("Remove account").click();
  await expect
    .element(
      page.getByText(
        "Remove me@example.com from Zephium? Its saved password and cached mail are deleted from this PC. Mail on the server is not touched.",
        { exact: true },
      ),
    )
    .toBeVisible();
  await page.getByRole("button", { name: m.mail_folder_prompt_cancel(), exact: true }).click();
  expect(native.removeAccount).not.toHaveBeenCalled();

  rightClick(accountHeader());
  await item("Remove account").click();
  native.accounts.mockResolvedValue(ok([]));
  await page.getByRole("button", { name: m.mail_settings_remove_yes(), exact: true }).click();
  await vi.waitFor(() => expect(native.removeAccount).toHaveBeenCalledWith("acc-1"));
  await expect.element(page.getByRole("heading", { name: "Add your email account" })).toBeVisible();
});

test("the account menu opens from the keyboard, keeps the frame still, and gives focus back to the header", async () => {
  withMail(message(1));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const header = accountHeader();
  const before = frameRects();

  header.focus();
  header.dispatchEvent(
    new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true }),
  );
  await expect.element(accountMenu("Work")).toBeVisible();
  expect(frameRects()).toEqual(before);

  await userEvent.keyboard("{Escape}");
  await expect.element(accountMenu("Work")).not.toBeInTheDocument();
  expect(document.activeElement).toBe(header);
  expect(frameRects()).toEqual(before);
});

/** The account menu in one interface language: labels fit, the menu stays in the window, the frame does not move. */
async function checkAccountLocale(language: "de" | "ru") {
  withMail(message(1));
  await applyLanguage(language);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const before = frameRects();

  rightClick(accountHeader());
  await expect.element(page.getByRole("menu")).toBeVisible();
  expect(frameRects()).toEqual(before);
  const entries = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  expect(entries.length).toBeGreaterThan(0);
  for (const entry of entries) {
    expect(entry.scrollWidth).toBeLessThanOrEqual(entry.clientWidth + 1);
  }
  const box = rect(document.querySelector('[role="menu"]'));
  expect(box && box.x + box.width).toBeLessThanOrEqual(window.innerWidth);

  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
}

test("the account menu fits long German labels and keeps the frame still", async () => {
  await checkAccountLocale("de");
});

test("the account menu fits long Russian labels and keeps the frame still", async () => {
  await checkAccountLocale("ru");
});

/** The account menu in one theme: it opens with its own surface and the frame does not move. */
async function checkAccountTheme(theme: "light" | "dark") {
  document.documentElement.dataset.theme = theme;
  withMail(message(1));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const before = frameRects();
  rightClick(accountHeader());
  await expect.element(page.getByRole("menu")).toBeVisible();
  expect(frameRects()).toEqual(before);
  const surface = getComputedStyle(document.querySelector('[role="menu"]')!).backgroundColor;
  expect(surface).not.toBe("rgba(0, 0, 0, 0)");
  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
}

test("the account menu opens in light theme and keeps the frame still", async () => {
  await checkAccountTheme("light");
});

test("the account menu opens in dark theme and keeps the frame still", async () => {
  await checkAccountTheme("dark");
});

// Ask AI rows (T-455): the message menu offers them only while an AI app is ready.
const askRow = () => page.getByRole("menuitem", { name: m.assist_mail_ask(), exact: true });
const activeText = () => document.activeElement?.textContent?.trim();

/** The toolbar's Ask AI button shows only once AI is usable, so waiting for it waits for the scan. */
async function readyAi(...messages: ReturnType<typeof message>[]) {
  aiState.apps = [aiApp("claude_code", "ready")];
  withMail(...messages);
  native.message.mockResolvedValue(ok(body(messages[0]!)));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  // The toolbar's Ask slot holds a disabled button while no message is open: wait for it in the DOM.
  await expect.poll(() => document.querySelector("[data-ask-slot] button")).not.toBeNull();
}

test("the message menu has no Ask AI row while no AI app is ready, and the frame stays still", async () => {
  aiState.apps = [aiApp("claude_code", "missing")];
  withMail(message(1));
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const before = frameRects();
  await openMenuOn(1);
  await expect.element(item("Move to…")).toBeVisible();
  await expect.element(askRow()).not.toBeInTheDocument();
  expect(frameRects()).toEqual(before);
});

test("with an AI app ready the message menu offers Ask AI, and opening it keeps the frame still", async () => {
  await readyAi(message(1));
  const before = frameRects();
  await openMenuOn(1);
  await expect.element(askRow()).toBeVisible();
  expect(frameRects()).toEqual(before);
  await askRow().click();
  await expect.element(item(m.assist_suggest_summarize())).toBeVisible();
  expect(frameRects()).toEqual(before);
});

const askActions = [
  ["summarize", () => m.assist_suggest_summarize()],
  ["draft_reply", () => m.assist_mail_menu_draft_reply()],
  ["translate", () => m.assist_mail_menu_translate()],
] as const;

for (const [preset, label] of askActions) {
  test(`Ask AI > ${preset} sets the request with the chosen mail and opens the panel`, async () => {
    await readyAi(message(1));
    await openMenuOn(1);
    await askRow().click();
    await item(label()).click();
    await vi.waitFor(() => expect(askRequest.pending()?.preset).toBe(preset));
    const request = askRequest.pending()!;
    expect(request.mail.refs.map((ref) => ref.uid)).toEqual([1]);
    // The subject is only a label for the panel's chip; what Rust receives is the ids.
    expect(Object.keys(request.mail.refs[0]!).sort()).toEqual(["account", "folder", "uid"]);
    expect(aiState.openTool).toHaveBeenCalledWith("ai");
    expect(native.setFlags).not.toHaveBeenCalled();
    expect(native.move).not.toHaveBeenCalled();
    expect(native.del).not.toHaveBeenCalled();
  });
}

test("Ask AI opens from the keyboard: the Menu key, arrows to the row, then Enter on an action", async () => {
  await readyAi(message(1));
  rowEl(1).focus();
  rowEl(1).dispatchEvent(
    new KeyboardEvent("keydown", { key: "ContextMenu", bubbles: true, cancelable: true }),
  );
  await expect.element(menu()).toBeVisible();
  for (let step = 0; step < 20 && activeText() !== m.assist_mail_ask(); step++) {
    await userEvent.keyboard("{ArrowDown}");
  }
  expect(activeText()).toBe(m.assist_mail_ask());
  await userEvent.keyboard("{Enter}");
  await expect.element(item(m.assist_suggest_summarize())).toBeVisible();
  for (let step = 0; step < 5 && activeText() !== m.assist_suggest_summarize(); step++) {
    await userEvent.keyboard("{ArrowDown}");
  }
  expect(activeText()).toBe(m.assist_suggest_summarize());
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(askRequest.pending()?.preset).toBe("summarize"));
  expect(aiState.openTool).toHaveBeenCalledWith("ai");
});

test("Add as task is present in the message menu when a profile is active and absent without one", async () => {
  withMail(message(1));
  const withoutProfile = await render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openMenuOn(1);
  await expect.element(item(m.mail_menu_create_event())).toBeVisible();
  await expect.element(item(m.mail_menu_create_task())).not.toBeInTheDocument();
  await withoutProfile.unmount();

  withMail(message(1));
  render(MailPage, { profile: "prof-1" });
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  await openMenuOn(1);
  await expect.element(item(m.mail_menu_create_event())).toBeVisible();
  await expect.element(item(m.mail_menu_create_task())).toBeVisible();
});
