import { expect, vi } from "vitest";
import { page } from "vitest/browser";
import { remembered } from "$domain/remembered";
import { disposeAllMailStores } from "$domain/mail";
import { askRequest } from "$domain/ai";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { account, folders, message, ok, pageOf } from "./fixtures";
import { aiState, native } from "./menu-native";

/** Puts everything a mail menu test changed back; for `afterEach`. */
export async function resetMail() {
  disposeAllMailStores();
  remembered.remove("zephium.mail.folders.v1");
  remembered.remove("zephium.mail.labels.v1");
  for (const mock of Object.values(native)) mock.mockReset();
  aiState.apps = [];
  aiState.settings = {};
  aiState.openTool.mockClear();
  askRequest.clear();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
  vi.restoreAllMocks();
}

export function withMail(...messages: ReturnType<typeof message>[]) {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf(messages));
  native.setFlags.mockResolvedValue(ok(null));
  native.move.mockResolvedValue(ok(null));
  native.copy.mockResolvedValue(ok(null));
  native.del.mockResolvedValue(ok(null));
}

export const rows = () => [...document.querySelectorAll<HTMLElement>("button.row")];
/** The row of message `uid`, found by its subject: rows leave the list when they are moved. */
export const rowEl = (uid: number) =>
  rows().find((row) => row.querySelector(".subject")?.textContent?.trim() === `Subject ${uid}`)!;
export const chosenSubjects = () =>
  [...document.querySelectorAll<HTMLElement>('li[aria-selected="true"] .subject')].map(
    (el) => el.getAttribute("aria-label") || el.textContent?.trim(),
  );
// The menu is named in the interface language, so the name is read when it is asked for.
export const menu = () => page.getByRole("menu", { name: m.mail_actions() });
export const item = (name: string) => page.getByRole("menuitem", { name, exact: true });

export const rect = (el: Element | null) => {
  if (!el) return null;
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

/** Where the frame's containers and the rows sit: none of this may move when a menu opens or closes. */
export function frameRects() {
  return {
    side: rect(document.querySelector(".side")),
    listcol: rect(document.querySelector(".listcol")),
    listHead: rect(document.querySelector(".list-head")),
    bar: rect(document.querySelector(".bar")),
    detail: rect(document.querySelector(".detail")),
    rows: rows().map(rect),
  };
}

/** A right click on a row: a real press focuses the row first, then the menu opens at the pointer. */
export function rightClick(el: HTMLElement) {
  el.focus();
  el.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 220,
      clientY: 180,
      detail: 1,
    }),
  );
}

export async function openMenuOn(uid: number) {
  rightClick(rowEl(uid));
  await expect.element(menu()).toBeVisible();
}

/** The words of every row of the open menu. */
export const menuLabels = () =>
  [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].map(
    (el) => el.getAttribute("aria-label") || el.textContent?.trim(),
  );

export const folderEl = (name: string) =>
  [...document.querySelectorAll<HTMLElement>("nav button.folder")].find(
    (el) => el.querySelector(".name")?.textContent?.trim() === name,
  )!;
