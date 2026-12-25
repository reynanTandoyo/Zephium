import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { remembered } from "$domain/remembered";
import { disposeAllMailStores, mailSidebar, MAIL_SIDEBAR_KEY } from "$domain/mail";
import MailPage from "../components/MailPage.svelte";

// T-716: the folder column folds into a slim icon rail and back; the message
// list and the reading pane keep their own boxes, and the choice is kept.
const native = vi.hoisted(() => ({ messages: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { account, folders, message, ok, pageOf } = await import("./fixtures");
  native.messages.mockImplementation(async () => pageOf([message(1)]));
  return mockBindings({
    mailAccounts: async () => ok([account]),
    mailFolders: async () => ok(folders),
    mailMessages: native.messages,
    mailWatch: async () => ok(null),
    mailSync: async () => ok(folders),
  } as never);
});

afterEach(() => {
  if (mailSidebar.compact) mailSidebar.toggle();
  disposeAllMailStores();
});

const width = (el: Element) => Math.round(el.getBoundingClientRect().width);

test("Fold shrinks the folder column to an icon rail, keeps the choice, and Show brings it back", async () => {
  await page.viewport(1300, 800);
  const screen = await render(MailPage);
  screen.container.style.cssText = "inline-size:1280px;block-size:760px";
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  const side = screen.container.querySelector<HTMLElement>("aside.side")!;
  const list = screen.container.querySelector<HTMLElement>(".listcol")!;
  const fullSide = width(side);
  const listWidth = width(list);

  await page.getByRole("button", { name: "Fold the folder list" }).click();
  const rail = page.getByRole("toolbar", { name: "Folders" });
  await expect.element(rail).toBeVisible();
  expect(width(side)).toBeLessThan(fullSide);
  expect(width(side)).toBeLessThanOrEqual(56);
  expect(width(list)).toBe(listWidth);
  expect(remembered.get(MAIL_SIDEBAR_KEY)).toBe("compact");
  expect(screen.container.querySelector("nav.tree")).toBeNull();

  // The rail still reaches the role folders.
  await rail.getByRole("button", { name: /^Sent/u }).click();
  await expect.poll(() => native.messages.mock.calls.some((call) => call[1] === "Sent")).toBe(true);

  await page.getByRole("button", { name: "Show the folder list" }).click();
  await expect.element(page.getByRole("navigation", { name: "Folders" })).toBeVisible();
  expect(width(side)).toBe(fullSide);
  expect(remembered.get(MAIL_SIDEBAR_KEY)).toBe("full");
});

test("in a small window the folder column folds by itself, opens on request, and the kept choice stays (T-1204)", async () => {
  await page.viewport(1040, 760);
  const screen = await render(MailPage);
  screen.container.style.cssText = "inline-size:1000px;block-size:720px";
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  await expect.element(page.getByRole("toolbar", { name: "Folders" })).toBeVisible();
  const kept = remembered.get(MAIL_SIDEBAR_KEY);
  const detail = screen.container.querySelector<HTMLElement>(".detail")!;
  expect(width(detail)).toBeGreaterThan(500);

  await page.getByRole("button", { name: "Show the folder list" }).click();
  await expect.element(page.getByRole("navigation", { name: "Folders" })).toBeVisible();
  expect(remembered.get(MAIL_SIDEBAR_KEY)).toBe(kept);
  await page.getByRole("button", { name: "Fold the folder list" }).click();
  await expect.element(page.getByRole("toolbar", { name: "Folders" })).toBeVisible();

  screen.container.style.inlineSize = "1300px";
  await expect.element(page.getByRole("navigation", { name: "Folders" })).toBeVisible();
});
