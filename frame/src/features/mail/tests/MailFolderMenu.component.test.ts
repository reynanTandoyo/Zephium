import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import type { MailFolderV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";
import { folders, message, ok } from "./fixtures";
import { native } from "./menu-native";
import {
  frameRects,
  item,
  rect,
  resetMail,
  rightClick,
  withMail,
  menuLabels,
  folderEl,
} from "./menu-page";

vi.mock("$session/tools.svelte", async () => ({
  open: (await import("./menu-native")).aiState.openTool,
}));
vi.mock("$shared/ipc/bindings", async () => (await import("./menu-native")).nativeBindings());

afterEach(resetMail);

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

const folderMenu = (name: string) => page.getByRole("menu", { name });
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
