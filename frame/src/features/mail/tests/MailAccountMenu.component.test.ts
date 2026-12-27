import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";
import { account, folders, message, ok } from "./fixtures";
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
