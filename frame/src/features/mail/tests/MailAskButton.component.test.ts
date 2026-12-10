import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { askRequest } from "$domain/ai";
import { preferences } from "$domain/preferences";
import type { WorkAiAppV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { aiApp } from "$shared/testing/work-models";
import MailPage from "../components/MailPage.svelte";

// The Ask AI button hands the Ask panel a preset and the ids of the open
// mail. It never reads, sends, moves or deletes mail itself.
const native = vi.hoisted(() => ({
  settings: {} as Record<string, string>,
  apps: [] as WorkAiAppV1[],
  gate: Promise.resolve(),
  kind: "regular",
  openTool: vi.fn(),
  flags: vi.fn(),
  send: vi.fn(),
  move: vi.fn(),
  del: vi.fn(),
}));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$session/tools.svelte", () => ({ open: native.openTool }));
vi.mock("$domain/tabs", async (original) => {
  const actual = await original<typeof import("$domain/tabs")>();
  // No profile id: each page keeps its own store, so no state passes between tests.
  return { tabs: { ...actual.tabs, profile: () => ({ kind: native.kind }) } };
});
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { account, body, folders, message, ok, pageOf } = await import("./fixtures");
  const first = message(1, { subject: "Quarterly numbers" });
  const second = message(2, {
    subject: "Re: Quarterly numbers",
    in_reply_to: "<m1@x>",
    references: ["<m1@x>"],
    date: first.date! + 30,
  });
  return mockBindings({
    mailAccounts: async () => ok([account]),
    mailFolders: async () => ok(folders),
    mailMessages: async () => pageOf([second, first]),
    mailMessage: async (_account: string, _folder: string, uid: number) =>
      ok(body(uid === 2 ? second : first, { text: "Private body text" })),
    mailSetFlags: async (...args: unknown[]) => {
      native.flags(...args);
      return ok(null);
    },
    mailWatch: async () => ok(null),
    mailSearch: async () => pageOf([second, first]),
    mailContacts: async () => ok([]),
    mailRules: async () => ok([]),
    mailSend: native.send,
    mailMove: native.move,
    mailDelete: native.del,
    workAiApps: async () => {
      await native.gate;
      return { apps: native.apps };
    },
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async () => ({ accepted: true, operation_id: null }),
  } as never);
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x, y, width, height };
};
const settle = (ms = 200) => new Promise((done) => setTimeout(done, ms));
const bar = () => document.querySelector<HTMLElement>("[role=toolbar]")!;
const slot = () => document.querySelector<HTMLElement>("[data-ask-slot]")!;
/** Every control of the bar but the Ask slot, and the bar itself. */
const others = () => ({
  bar: rect(bar()),
  controls: [...bar().children].filter((el) => el !== slot()).map(rect),
});
const askButton = () => slot().querySelector<HTMLButtonElement>("button");

beforeEach(async () => {
  native.settings = {};
  native.apps = [aiApp("claude_code", "ready")];
  native.gate = Promise.resolve();
  native.kind = "regular";
  askRequest.clear();
  await page.viewport(1280, 800);
});

afterEach(async () => {
  vi.clearAllMocks();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  preferences.dispose();
});

async function show(open = true) {
  preferences.dispose();
  await preferences.init();
  render(MailPage);
  await expect.element(page.getByRole("toolbar")).toBeVisible();
  if (open) {
    await page
      .getByRole("button", { name: /Quarterly numbers/u })
      .first()
      .click();
    await expect.element(page.getByText("Private body text")).toBeVisible();
  }
  await settle();
}

test("hidden while AI is switched off", async () => {
  native.settings = { "ai.enabled": "false" };
  await show();
  expect(askButton()).toBeNull();
  expect(rect(slot()).width).toBe(28);
});

test("hidden when no AI app is installed and signed in", async () => {
  native.apps = [aiApp("claude_code", "sign_in_needed"), aiApp("antigravity", "missing")];
  await show();
  expect(askButton()).toBeNull();
});

test("hidden in a private window", async () => {
  native.kind = "incognito";
  await show();
  expect(askButton()).toBeNull();
});

test("disabled while no message is open", async () => {
  await show(false);
  const button = askButton()!;
  expect(button.getAttribute("aria-label") ?? button.textContent).toContain(m.assist_mail_ask());
  expect(button.disabled).toBe(true);
  expect(askRequest.pending()).toBeNull();
});

const entries = [
  ["summarize", () => m.assist_suggest_summarize()],
  ["draft_reply", () => m.assist_mail_menu_draft_reply()],
  ["translate", () => m.assist_mail_menu_translate()],
  ["explain", () => m.assist_mail_menu_explain()],
  ["extract", () => m.assist_mail_menu_extract()],
  ["suggest", () => m.assist_mail_menu_suggest()],
  ["sort_label", () => m.assist_mail_menu_sort_label()],
  ["find", () => m.assist_mail_menu_find()],
] as const;

for (const [preset, label] of entries) {
  test(`${preset} sets the request with the mail ids and opens the panel`, async () => {
    await show();
    await page.getByRole("button", { name: m.assist_mail_ask() }).click();
    await page.getByRole("menuitem", { name: label() }).click();
    const request = askRequest.pending()!;
    expect(request.preset).toBe(preset);
    expect(request.mail.scope).toBe(
      preset === "sort_label" || preset === "find" ? "selection" : "thread",
    );
    expect(request.mail.refs).toEqual([
      { account: "acc-1", folder: "INBOX", uid: 2 },
      { account: "acc-1", folder: "INBOX", uid: 1 },
    ]);
    const size = new TextEncoder().encode(JSON.stringify(request)).length;
    expect(size).toBeLessThan(24 * 1024);
    expect(JSON.stringify(request)).not.toContain("Private body text");
    expect(native.openTool).toHaveBeenCalledExactlyOnceWith("ai");
    expect(native.send).not.toHaveBeenCalled();
    expect(native.move).not.toHaveBeenCalled();
    expect(native.del).not.toHaveBeenCalled();
  });
}

test("the other toolbar buttons do not move when the button appears", async () => {
  let release!: () => void;
  native.gate = new Promise((done) => (release = done));
  await show();
  expect(askButton()).toBeNull();
  const before = { ...others(), slot: rect(slot()) };
  release();
  await expect.poll(() => askButton()).not.toBeNull();
  await settle();
  expect({ ...others(), slot: rect(slot()) }).toEqual(before);
});

test("keyboard only: Tab reaches the button, arrows move, Escape returns to it, Enter chooses", async () => {
  await show();
  const trigger = page.getByRole("button", { name: m.assist_mail_ask() });
  page.getByRole("button", { name: m.mail_action_delete() }).element().focus();
  await userEvent.tab();
  await expect.element(trigger).toHaveFocus();
  expect(trigger.element().matches(":focus-visible")).toBe(true);
  await userEvent.keyboard("{Enter}");
  const menu = page.getByRole("menu");
  await expect.element(menu).toBeVisible();
  await settle(150);
  const focused = () => document.activeElement?.textContent?.trim();
  expect(focused()).toBe(m.assist_suggest_summarize());
  await userEvent.keyboard("{ArrowDown}");
  await expect.poll(focused).toBe(m.assist_mail_menu_draft_reply());
  expect(menu.element().contains(document.activeElement)).toBe(true);
  // Letters belong to the open menu, not to Mail's shortcuts (S flags a message).
  await userEvent.keyboard("s");
  await settle(100);
  expect(native.flags).not.toHaveBeenCalled();
  await userEvent.keyboard("{Escape}");
  await expect.element(trigger).toHaveFocus();
  expect(askRequest.pending()).toBeNull();

  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("menu")).toBeVisible();
  await settle(150);
  await userEvent.keyboard("{ArrowDown}");
  await expect.poll(focused).toBe(m.assist_mail_menu_draft_reply());
  await userEvent.keyboard("{ArrowDown}");
  await expect.poll(focused).toBe(m.assist_mail_menu_translate());
  await userEvent.keyboard("{Enter}");
  expect(askRequest.pending()?.preset).toBe("translate");
});

for (const theme of ["light", "dark"]) {
  for (const locale of ["en", "de", "ru"]) {
    test(`the menu fits and the bar stays put (${locale}, ${theme})`, async () => {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = theme;
      await show();
      const before = { ...others(), slot: rect(slot()) };
      const trigger = askButton()!;
      expect(trigger.getAttribute("aria-label")).toBe(m.assist_mail_ask());
      const box = rect(slot());
      const own = rect(trigger);
      expect(own.x).toBeGreaterThanOrEqual(box.x - 0.5);
      expect(own.x + own.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
      expect(box.x + box.width).toBeLessThanOrEqual(rect(bar()).x + rect(bar()).width);

      trigger.click();
      const menu = page.getByRole("menu");
      await expect.element(menu).toBeVisible();
      await settle();
      expect({ ...others(), slot: rect(slot()) }).toEqual(before);
      const panel = menu.element() as HTMLElement;
      const frame = rect(panel);
      expect(frame.x).toBeGreaterThanOrEqual(0);
      expect(frame.x + frame.width).toBeLessThanOrEqual(window.innerWidth);
      for (const item of panel.querySelectorAll<HTMLElement>("[role=menuitem]")) {
        const r = rect(item);
        expect(r.x).toBeGreaterThanOrEqual(frame.x - 0.5);
        expect(r.x + r.width).toBeLessThanOrEqual(frame.x + frame.width + 0.5);
        const clipped = item.scrollWidth > item.clientWidth + 1;
        expect(!clipped || getComputedStyle(item).textOverflow === "ellipsis").toBe(true);
      }
      await userEvent.keyboard("{Escape}");
      await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
      await settle();
      expect({ ...others(), slot: rect(slot()) }).toEqual(before);
    });
  }
}

test("hovering the Ask AI button shows its name like the other toolbar buttons (T-696)", async () => {
  await show();
  const button = askButton()!;
  expect(button).not.toBeNull();
  button.dispatchEvent(new PointerEvent("pointerenter", { bubbles: true }));
  button.dispatchEvent(new MouseEvent("mouseenter", { bubbles: true }));
  button.focus();
  const tip = () => document.getElementById("zephium-shared-tooltip");
  await expect
    .poll(() => (tip()?.hidden === false ? tip()?.textContent : null))
    .toContain("Ask AI");
  // The accessible name stays the plain action.
  expect(button.getAttribute("aria-label") ?? button.textContent).toMatch(/Ask AI/u);
});
