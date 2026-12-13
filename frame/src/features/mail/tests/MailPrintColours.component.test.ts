// T-767: a printed message is ink on white whatever the theme, and the page
// has no margin for WebView2 to draw its own (US-dated) header and footer in.
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import * as m from "$shared/i18n/messages";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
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
    framePrint: native.framePrint,
  });
});

afterEach(() => {
  disposeAllMailStores();
  for (const mock of Object.values(native)) mock.mockReset();
  delete document.documentElement.dataset.theme;
});

/** The colour's channels, for "near black" and "white" checks. */
function channels(colour: string): number[] {
  const values = colour.match(/[\d.]+/gu)?.map(Number) ?? [];
  return values.slice(0, 3);
}
const nearBlack = (colour: string) => channels(colour).every((value) => value <= 80);

type Printed = {
  text: string;
  label: string;
  background: string;
  pageRule: string | null;
};

async function printWithTheme(theme: "dark" | "light"): Promise<Printed> {
  document.documentElement.dataset.theme = theme;
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.setFlags.mockResolvedValue(ok(null));
  native.message.mockResolvedValue(ok(body(message(1), { text: "Print me" })));
  let printed: Printed | null = null;
  native.framePrint.mockImplementation(async () => {
    const copy = document.querySelector<HTMLElement>("[data-mail-print]")!;
    const text = [...copy.querySelectorAll<HTMLElement>("*")].find(
      (el) => el.childElementCount === 0 && el.textContent?.trim() === "Print me",
    )!;
    // The header labels (To, Cc) are the faintest text of a message.
    const label = [...copy.querySelectorAll<HTMLElement>("dt")].find(
      (el) => el.textContent?.trim() === m.mail_to(),
    )!;
    printed = {
      text: getComputedStyle(text).color,
      label: getComputedStyle(label).color,
      background: getComputedStyle(copy).backgroundColor,
      pageRule: document.querySelector("style[data-mail-print-page]")?.textContent ?? null,
    };
    return true;
  });
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const row = document.querySelector<HTMLElement>("button.row")!;
  row.focus();
  row.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 220, clientY: 180 }),
  );
  await page.getByRole("menuitem", { name: m.mail_menu_print(), exact: true }).click();
  await vi.waitFor(() => expect(native.framePrint).toHaveBeenCalledOnce());
  return printed!;
}

for (const theme of ["dark", "light"] as const) {
  test(`a message printed in the ${theme} theme is near-black text on white (T-767)`, async () => {
    const printed = await printWithTheme(theme);
    expect(nearBlack(printed.text), printed.text).toBe(true);
    expect(nearBlack(printed.label), printed.label).toBe(true);
    expect(channels(printed.background)).toEqual([255, 255, 255]);
  });
}

test("the page has no margin while printing, so no browser header or footer, and it goes after (T-767)", async () => {
  const printed = await printWithTheme("dark");
  expect(printed.pageRule?.replace(/\s+/gu, "")).toBe("@page{margin:0;}");
  window.dispatchEvent(new Event("afterprint"));
  expect(document.querySelector("style[data-mail-print-page]")).toBeNull();
  expect(document.querySelector("[data-mail-print]")).toBeNull();
});

test("a print the host could not open leaves no page rule behind (T-767)", async () => {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.setFlags.mockResolvedValue(ok(null));
  native.message.mockResolvedValue(ok(body(message(1), { text: "Print me" })));
  native.framePrint.mockResolvedValue(false);
  render(MailPage);
  await expect.element(page.getByRole("button", { name: /Subject 1\b/u })).toBeVisible();
  const row = document.querySelector<HTMLElement>("button.row")!;
  row.focus();
  row.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 220, clientY: 180 }),
  );
  await page.getByRole("menuitem", { name: m.mail_menu_print(), exact: true }).click();
  await vi.waitFor(() => expect(native.framePrint).toHaveBeenCalledOnce());
  await vi.waitFor(() => expect(document.querySelector("style[data-mail-print-page]")).toBeNull());
});
