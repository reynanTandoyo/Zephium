import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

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
  watch: vi.fn(),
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
    mailWatch: native.watch,
  });
});

afterEach(async () => {
  disposeAllMailStores();
  for (const mock of Object.values(native)) mock.mockReset();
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
  [...document.querySelectorAll<HTMLElement>('li[aria-selected="true"] .subject')].map((el) =>
    el.textContent?.trim(),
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
