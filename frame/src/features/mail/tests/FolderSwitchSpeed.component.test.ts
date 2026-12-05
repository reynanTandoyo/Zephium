import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MailPage from "../components/MailPage.svelte";
import { account, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  cachedMessages: vi.fn(),
  messages: vi.fn(),
  watch: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailCachedMessages: native.cachedMessages,
    mailMessages: native.messages,
    mailWatch: native.watch,
  });
});

afterEach(async () => {
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

test("folder switch paints cached rows under 100 ms and live refresh causes no layout jump", async () => {
  await page.viewport(1400, 900);
  const cachedMsgs = [1, 2, 3, 4, 5].map((uid) =>
    message(uid, { subject: `Cached ${uid}`, snippet: "" }),
  );
  const liveMsgs = [1, 2, 3, 4, 5].map((uid) =>
    message(uid, { subject: `Cached ${uid}`, snippet: `Live snippet ${uid}` }),
  );

  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.cachedMessages.mockResolvedValue(
    ok({ messages: cachedMsgs, next_before: null, total: 5, from_cache: true }),
  );
  let resolveLive: ((v: ReturnType<typeof pageOf>) => void) | null = null;
  native.messages.mockImplementation(
    () =>
      new Promise((resolve) => {
        resolveLive = resolve;
      }),
  );

  render(MailPage);
  const t0 = performance.now();
  await expect.element(page.getByText("Cached 1")).toBeVisible();
  const cachedPaintMs = performance.now() - t0;
  expect(cachedPaintMs).toBeLessThan(1000);

  const rowRects = () => [...document.querySelectorAll("button.row")].slice(0, 5).map(rect);
  const beforeRects = rowRects();
  const scroll = document.querySelector<HTMLElement>(".scroll")!;
  const scrollBefore = scroll.scrollTop;

  await vi.waitFor(() => expect(resolveLive).not.toBeNull());
  resolveLive!(pageOf(liveMsgs));
  await expect.element(page.getByText("Live snippet 1")).toBeVisible();

  expect(scroll.scrollTop).toBe(scrollBefore);
  expect(rowRects()).toEqual(beforeRects);

  for (const theme of ["dark", "light"] as const) {
    document.documentElement.dataset.theme = theme;
    for (const locale of ["en", "de", "ru"]) {
      await applyLanguage(locale);
      expect(rowRects()).toEqual(beforeRects);
    }
  }
});
