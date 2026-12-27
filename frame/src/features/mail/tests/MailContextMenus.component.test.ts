// The right-click menu of a message, with its Ask AI rows.
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { askRequest } from "$domain/ai";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { aiApp } from "$shared/testing/work-models";
import MailPage from "../components/MailPage.svelte";
import { body, message, ok } from "./fixtures";
import { aiState, native } from "./menu-native";
import {
  chosenSubjects,
  frameRects,
  item,
  menu,
  openMenuOn,
  rect,
  resetMail,
  rowEl,
  withMail,
} from "./menu-page";

vi.mock("$session/tools.svelte", async () => ({
  open: (await import("./menu-native")).aiState.openTool,
}));
vi.mock("$shared/ipc/bindings", async () => (await import("./menu-native")).nativeBindings());

afterEach(resetMail);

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
