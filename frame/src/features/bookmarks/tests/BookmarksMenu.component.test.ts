import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import type { BookmarkCall, BookmarkResponse, BookmarkView } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import BookmarksPanel from "../components/BookmarksPanel.svelte";

const view = (id: string, title: string, url: string | null, children = 0): BookmarkView => ({
  id,
  title,
  url,
  icon: null,
  children,
  parent: null,
});

const top = [
  view("1", "Reading", null, 2),
  view("2", "Zephium", "https://zephium.app/"),
];

const native = vi.hoisted(() => ({
  call: vi.fn(),
  open: vi.fn(async () => ({ operation_id: null, accepted: true })),
  popup: vi.fn(async () => null),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    bookmarkCall: native.call,
    browserOpenUrl: native.open,
    bookmarkMenuPopup: native.popup,
  });
});

function answer(call: BookmarkCall): BookmarkResponse {
  if (call.kind === "list" || call.kind === "reveal") {
    return { kind: "listing", folder: null, path: [], items: top };
  }
  return { kind: "saved", id: null };
}

function rightClick(el: HTMLElement) {
  el.focus();
  el.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 120,
      clientY: 120,
      detail: 1,
    }),
  );
}

afterEach(() => {
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

test("right-clicking a bookmark opens the shared DOM menu with quick actions and Open", async () => {
  native.call.mockImplementation(async (_profile: string, call: BookmarkCall) => answer(call));
  const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);

  const screen = await render(BookmarksPanel, { profile: "p", query: "" });
  await expect.element(screen.getByRole("button", { name: /Zephium/u })).toBeVisible();

  const linkRow = document.querySelector<HTMLElement>('[data-bookmark-id="2"] .open')!;
  rightClick(linkRow);
  await expect.element(page.getByRole("menu", { name: "Zephium" })).toBeVisible();
  expect(native.popup).not.toHaveBeenCalled();

  expect(document.querySelectorAll(".ui-menu-actions .ui-menu-action")).toHaveLength(4);
  await expect
    .element(page.getByRole("menuitem", { name: m.native_open(), exact: true }))
    .toBeVisible();

  await page.getByRole("menuitem", { name: m.native_copy_link(), exact: true }).click();
  await vi.waitFor(() => expect(writeText).toHaveBeenCalledWith("https://zephium.app/"));

  rightClick(linkRow);
  await expect.element(page.getByRole("menu", { name: "Zephium" })).toBeVisible();
  await page.getByRole("menuitem", { name: m.native_rename(), exact: true }).click();
  await expect.element(screen.getByRole("textbox", { name: "Rename" })).toBeVisible();
});

test("right-clicking a folder shows Rename and Delete folder in the quick row", async () => {
  native.call.mockImplementation(async (_profile: string, call: BookmarkCall) => answer(call));

  const screen = await render(BookmarksPanel, { profile: "p", query: "" });
  await expect.element(screen.getByRole("button", { name: /Reading/u }).first()).toBeVisible();

  const folderRow = document.querySelector<HTMLElement>('[data-bookmark-id="1"] .open')!;
  rightClick(folderRow);
  await expect.element(page.getByRole("menu", { name: "Reading" })).toBeVisible();
  expect(native.popup).not.toHaveBeenCalled();

  expect(document.querySelectorAll(".ui-menu-actions .ui-menu-action")).toHaveLength(2);
  await expect
    .element(page.getByRole("menuitem", { name: m.native_rename(), exact: true }))
    .toBeVisible();
  await expect
    .element(page.getByRole("menuitem", { name: m.native_delete_folder(), exact: true }))
    .toBeVisible();
  await expect
    .element(page.getByRole("menuitem", { name: m.native_open(), exact: true }))
    .toBeVisible();
});
