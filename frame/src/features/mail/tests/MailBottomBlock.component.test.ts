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
    tree: side.querySelector<HTMLElement>("nav.tree")!,
    foot: side.querySelector<HTMLElement>(".side-foot")!,
    list: screen.container.querySelector<HTMLElement>(".listcol")!,
  };
  return { screen, ...parts };
}

function syncButton(foot: HTMLElement) {
  const buttons = [...foot.querySelectorAll<HTMLButtonElement>("button")];
  expect(buttons).toHaveLength(1);
  return buttons[0]!;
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

test("the folder column ends with the sync button only and nothing moves", async () => {
  const { screen, side, tree, foot, list } = await open(1300);
  assertNoStrip(side);
  const sync = syncButton(foot);
  expect(sync.getAttribute("aria-label") ?? "").toContain(m.mail_sync());

  // The footer is exactly the sync button's row; the tree ends where it starts.
  const footBox = rect(foot);
  expect(footBox.height).toBeLessThanOrEqual(rect(sync).height + 17);
  expect(tree.getBoundingClientRect().bottom).toBeLessThanOrEqual(
    foot.getBoundingClientRect().top + 1,
  );
  expect(
    Math.abs(foot.getBoundingClientRect().bottom - side.getBoundingClientRect().bottom),
  ).toBeLessThanOrEqual(1);

  const before = { side: rect(side), tree: rect(tree), foot: rect(foot), list: rect(list) };
  // Switching folders and syncing change only what is inside.
  await page.getByRole("button", { name: "Sent", exact: true }).click();
  await settle();
  sync.click();
  await settle();
  expect(rect(side)).toEqual(before.side);
  expect(rect(tree)).toEqual(before.tree);
  expect(rect(foot)).toEqual(before.foot);
  expect({ x: rect(list).x, width: rect(list).width }).toEqual({
    x: before.list.x,
    width: before.list.width,
  });
  await screen.unmount();
});

test("at a narrow width the column still has no strip and keeps the sync button", async () => {
  const { screen, side, tree, foot, list } = await open(700);
  assertNoStrip(side);
  const sync = syncButton(foot);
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
      const { screen, side, tree, foot } = await open(1300);
      assertNoStrip(side);
      const sync = syncButton(foot);
      expect(sync.getAttribute("aria-label") ?? "", tag).toContain(m.mail_sync());
      const sideBox = rect(side);
      const syncBox = rect(sync);
      expect(syncBox.x + syncBox.width, tag).toBeLessThanOrEqual(sideBox.x + sideBox.width);
      expect(side.scrollWidth, tag).toBeLessThanOrEqual(side.clientWidth + 1);
      expect(tree.getBoundingClientRect().bottom, tag).toBeLessThanOrEqual(
        foot.getBoundingClientRect().top + 1,
      );
      await screen.unmount();
      screen.container.remove();
    }
  }
});

test("Tab reaches the sync button after the folders and focus stays visible", async () => {
  const { screen, side, foot } = await open(1300);
  const sync = syncButton(foot);
  const folderButtons = [...side.querySelectorAll<HTMLButtonElement>("nav.tree button")];
  folderButtons.at(-1)!.focus();
  await userEvent.keyboard("{Tab}");
  expect(document.activeElement).toBe(sync);
  expect(sync.matches(":focus-visible")).toBe(true);
  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(document.activeElement).toBe(folderButtons.at(-1));
  expect(side.contains(document.activeElement)).toBe(true);
  await screen.unmount();
});
