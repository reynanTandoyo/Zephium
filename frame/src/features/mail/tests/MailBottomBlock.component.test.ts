import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";

// The bottom of the Mail folder column holds only the sync button (T-335):
// no account address, no Accounts button and no settings gear. The folder
// list and the message list keep their boxes.
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { account, folders, message, ok, pageOf } = await import("./fixtures");
  const messages = [1, 2, 3].map((uid) => message(uid));
  return mockBindings({
    mailAccounts: async () => ok([account]),
    mailFolders: async () => ok(folders),
    mailCachedMessages: async () =>
      ok({ messages, next_before: null, total: messages.length, from_cache: true }),
    mailMessages: async () => pageOf(messages),
    mailWatch: async () => ok(null),
    mailSync: async () => ok(folders),
  } as never);
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x + window.scrollX),
    y: Math.round(y + window.scrollY),
    width: Math.round(width),
    height: Math.round(height),
  };
};

const settle = (ms = 200) => new Promise((done) => setTimeout(done, ms));

afterEach(async () => {
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

async function open(width: number) {
  await page.viewport(width, 800);
  const screen = await render(MailPage, { onopenaccounts: vi.fn() });
  screen.container.style.cssText = `inline-size:${width - 20}px;block-size:760px`;
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  const side = screen.container.querySelector<HTMLElement>("aside.side")!;
  const parts = {
    side,
    head: side.querySelector<HTMLElement>(".side-head")!,
    tree: side.querySelector<HTMLElement>("nav.tree")!,
    list: screen.container.querySelector<HTMLElement>(".listcol")!,
  };
  return { screen, ...parts };
}

function syncButton(head: HTMLElement) {
  const buttons = [...head.querySelectorAll<HTMLButtonElement>("button")];
  return buttons.find((button) =>
    (button.getAttribute("aria-label") ?? "").includes(m.mail_sync()),
  )!;
}

function addAccountButton(head: HTMLElement) {
  const buttons = [...head.querySelectorAll<HTMLButtonElement>("button")];
  return buttons.find((button) =>
    (button.getAttribute("aria-label") ?? "").includes(m.mail_settings_add()),
  )!;
}

function assertNoStrip(side: HTMLElement) {
  expect(side.textContent).not.toContain("me@example.com");
  expect(side.querySelector(".account-strip")).toBeNull();
  const names = [...side.querySelectorAll("button")].map(
    (button) => button.getAttribute("aria-label") ?? button.textContent?.trim() ?? "",
  );
  expect(names).not.toContain(m.section_accounts());
  expect(names).not.toContain(m.mail_settings_open());
}

test("the folder column keeps sync and Add account at the top and nothing moves", async () => {
  const { screen, side, head, tree, list } = await open(1300);
  assertNoStrip(side);
  expect(side.querySelector(".side-foot")).toBeNull();
  const sync = syncButton(head);
  const add = addAccountButton(head);
  expect(sync.getAttribute("aria-label") ?? "").toContain(m.mail_sync());
  expect(add.getAttribute("aria-label") ?? "").toContain(m.mail_settings_add());

  // Sync and Add account sit in the top header row above the folder tree.
  const headBox = rect(head);
  expect(headBox.y).toBeGreaterThanOrEqual(rect(side).y - 1);
  expect(head.getBoundingClientRect().bottom).toBeLessThanOrEqual(
    tree.getBoundingClientRect().top + 1,
  );

  const before = { side: rect(side), head: rect(head), tree: rect(tree), list: rect(list) };
  // Switching folders and syncing change only what is inside.
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await settle();
  sync.click();
  await settle();
  expect(rect(side)).toEqual(before.side);
  expect(rect(head)).toEqual(before.head);
  expect(rect(tree)).toEqual(before.tree);
  expect({ x: rect(list).x, width: rect(list).width }).toEqual({
    x: before.list.x,
    width: before.list.width,
  });
  await screen.unmount();
});

test("at a narrow width the column still has no strip and keeps the sync button", async () => {
  const { screen, side, head, tree, list } = await open(700);
  assertNoStrip(side);
  const sync = syncButton(head);
  const sideBox = rect(side);
  const syncBox = rect(sync);
  expect(syncBox.x).toBeGreaterThanOrEqual(sideBox.x);
  expect(syncBox.x + syncBox.width).toBeLessThanOrEqual(sideBox.x + sideBox.width);
  expect(rect(list).x).toBeGreaterThanOrEqual(sideBox.x + sideBox.width - 1);
  const before = { tree: rect(tree), list: rect(list) };
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await settle();
  expect(rect(tree)).toEqual(before.tree);
  expect({ x: rect(list).x, width: rect(list).width }).toEqual({
    x: before.list.x,
    width: before.list.width,
  });
  await screen.unmount();
});

test("German and Russian, dark and light: no strip and the sync button fits", async () => {
  for (const locale of ["de", "ru"]) {
    for (const look of ["dark", "light"]) {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = look;
      const tag = `${locale}/${look}`;
      const { screen, side, head, tree } = await open(1300);
      assertNoStrip(side);
      const sync = syncButton(head);
      expect(sync.getAttribute("aria-label") ?? "", tag).toContain(m.mail_sync());
      const sideBox = rect(side);
      const syncBox = rect(sync);
      expect(syncBox.x + syncBox.width, tag).toBeLessThanOrEqual(sideBox.x + sideBox.width);
      expect(side.scrollWidth, tag).toBeLessThanOrEqual(side.clientWidth + 1);
      expect(head.getBoundingClientRect().bottom, tag).toBeLessThanOrEqual(
        tree.getBoundingClientRect().top + 1,
      );
      await screen.unmount();
      screen.container.remove();
    }
  }
});

test("Tab reaches the sync and Add account buttons in the top header and focus stays visible", async () => {
  const { screen, side, head } = await open(1300);
  const sync = syncButton(head);
  const add = addAccountButton(head);
  sync.focus();
  expect(document.activeElement).toBe(sync);
  // Filter rules (T-702) sits between them.
  await userEvent.keyboard("{Tab}");
  expect(document.activeElement?.getAttribute("aria-label")).toBe(m.mail_menu_rules());
  await userEvent.keyboard("{Tab}");
  expect(document.activeElement).toBe(add);
  expect(add.matches(":focus-visible")).toBe(true);
  expect(side.contains(document.activeElement)).toBe(true);
  await screen.unmount();
});
