import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { hideTooltip } from "$shared/ui/Tooltip";
import MailPage from "../components/MailPage.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

// The Mail toolbar's icon buttons name their action and shortcut in the shared
// tooltip (T-339); the accessible name is the plain action.

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
  });
});

const hosts: HTMLElement[] = [];

afterEach(async () => {
  hideTooltip();
  for (const host of hosts.splice(0)) host.remove();
  for (const mock of Object.values(native)) mock.mockReset();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

type Box = { x: number; y: number; width: number; height: number };
const rect = (element: Element): Box => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};

/** A button of the message toolbar (a folder may share its name, e.g. Archive). */
const action = (label: string) =>
  page.getByRole("toolbar").getByRole("button", { name: label, exact: true });

const popup = () => document.getElementById("zephium-shared-tooltip");
const popupText = () => popup()?.querySelector("span")?.textContent ?? "";
const popupKeys = () => [...(popup()?.querySelectorAll("kbd") ?? [])].map((key) => key.textContent);
const popupShown = () => {
  const element = popup();
  return !!element && !element.hidden && element.style.display !== "none";
};

/** Mail with one read message open, in a host the size of the mode stage. */
async function openMessage(width = 1200) {
  const first = message(1);
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf([first]));
  native.message.mockResolvedValue(ok(body(first, { text: "Hello there" })));
  native.setFlags.mockResolvedValue(ok(null));
  const host = document.createElement("div");
  host.style.cssText = `display:flex;flex-direction:column;inline-size:${width}px;block-size:700px`;
  document.body.appendChild(host);
  hosts.push(host);
  await render(MailPage, { target: host });
  await page.getByRole("button", { name: /Subject 1/u }).click();
  await expect.element(page.getByText("Hello there")).toBeVisible();
  const bar = host.querySelector<HTMLElement>(".bar")!;
  return { host, bar };
}

const toolbar = [
  ["Reply", "R"],
  ["Reply all", "Shift+R"],
  ["Forward", "F"],
  ["Mark as unread", "U"],
  ["Flag", "S"],
  ["Archive", "E"],
  ["Mark as junk", "!"],
  ["Delete", "#"],
] as const;

test("hovering each toolbar button shows its name and shortcut after the delay, without moving the bar", async () => {
  await page.viewport(1280, 800);
  const { bar } = await openMessage();
  const before = rect(bar);
  for (const [label, keys] of toolbar) {
    const button = action(label);
    await expect.element(button).toBeVisible();
    // The accessible name is the action alone; no native title competes.
    expect(button.element().getAttribute("title")).toBeNull();
    const buttonBox = rect(button.element());
    await userEvent.hover(button.element());
    // Not at once: the tooltip waits about 400 ms.
    expect(popupShown()).toBe(false);
    await expect.poll(popupShown, { timeout: 2000 }).toBe(true);
    expect(popupText()).toBe(label);
    expect(popupKeys()).toEqual([keys]);
    // The tooltip floats: neither the button nor the bar moves.
    expect(rect(button.element())).toEqual(buttonBox);
    expect(rect(bar)).toEqual(before);
    await userEvent.unhover(button.element());
    await expect.poll(popupShown).toBe(false);
  }
});

test("the Move trigger has a tooltip with its name and keeps its accessible name", async () => {
  await page.viewport(1280, 800);
  const { bar } = await openMessage();
  const move = bar.querySelector<HTMLElement>(".mail-move:not(.mail-snooze):not(.mail-ask)")!;
  expect(move.getAttribute("aria-label")).toBe("Move to…");
  const before = rect(move);
  await userEvent.hover(move);
  await expect.poll(popupShown, { timeout: 2000 }).toBe(true);
  expect(popupText()).toBe("Move to…");
  expect(popupKeys()).toEqual([]);
  expect(rect(move)).toEqual(before);
});

test("keyboard focus shows the tooltip, Escape closes it and keeps the message and the focus", async () => {
  await page.viewport(1280, 800);
  const { bar } = await openMessage();
  const reply = action("Reply").element() as HTMLElement;
  reply.focus();
  await userEvent.keyboard("{Tab}");
  const replyAll = action("Reply all").element();
  expect(document.activeElement).toBe(replyAll);
  await expect.poll(popupShown, { timeout: 2000 }).toBe(true);
  expect(popupText()).toBe("Reply all");
  expect(popupKeys()).toEqual(["Shift+R"]);
  // The focus ring shows and the focus stays inside the toolbar.
  expect(getComputedStyle(replyAll).outlineStyle).not.toBe("none");
  expect(bar.contains(document.activeElement)).toBe(true);

  await userEvent.keyboard("{Escape}");
  await expect.poll(popupShown).toBe(false);
  expect(document.activeElement).toBe(replyAll);
  await expect.element(page.getByText("Hello there")).toBeVisible();

  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(document.activeElement).toBe(reply);
  await expect.poll(popupShown, { timeout: 2000 }).toBe(true);
  expect(popupText()).toBe("Reply");
});

test("in a narrow window with the Back button the tooltip stays inside the viewport", async () => {
  await page.viewport(720, 700);
  const { bar } = await openMessage(700);
  await expect.element(page.getByRole("button", { name: "Back" })).toBeVisible();
  for (const label of ["Reply", "Delete"]) {
    const button = action(label).element() as HTMLElement;
    await userEvent.hover(button);
    await expect.poll(popupShown, { timeout: 2000 }).toBe(true);
    const tip = rect(popup()!);
    expect(tip.x).toBeGreaterThanOrEqual(0);
    expect(tip.y).toBeGreaterThanOrEqual(0);
    expect(tip.x + tip.width).toBeLessThanOrEqual(window.innerWidth);
    expect(tip.y + tip.height).toBeLessThanOrEqual(window.innerHeight);
    await userEvent.unhover(button);
    await expect.poll(popupShown).toBe(false);
  }
  expect(rect(bar).width).toBeLessThanOrEqual(700);
});

for (const theme of ["light", "dark"] as const) {
  for (const [locale, reply, junk] of [
    ["de", "Antworten", "Als Spam markieren"],
    ["ru", "Ответить", "Это спам"],
  ] as const) {
    test(`in ${theme} and ${locale} the tooltip names the action in the language and stays on screen`, async () => {
      document.documentElement.dataset.theme = theme;
      await page.viewport(1280, 800);
      const { host, bar } = await openMessage();
      await applyLanguage(locale);
      const before = rect(bar);
      for (const label of [reply, junk]) {
        const button = action(label);
        await expect.element(button).toBeVisible();
        await userEvent.hover(button.element());
        await expect.poll(popupShown, { timeout: 2000 }).toBe(true);
        expect(popupText()).toBe(label);
        const tip = rect(popup()!);
        expect(tip.x + tip.width).toBeLessThanOrEqual(window.innerWidth);
        // The long label wraps inside the tooltip's own width cap.
        expect(tip.width).toBeLessThanOrEqual(280);
        await userEvent.unhover(button.element());
        await expect.poll(popupShown).toBe(false);
      }
      expect(rect(bar)).toEqual(before);
      expect(rect(bar).x + rect(bar).width).toBeLessThanOrEqual(
        rect(host).x + rect(host).width + 1,
      );
    });
  }
}
