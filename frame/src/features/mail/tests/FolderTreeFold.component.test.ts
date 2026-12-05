import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { folderFold, MailStore } from "$domain/mail";
import * as m from "$shared/i18n/messages";
import type { MailAccountV1, MailFolderV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import FolderTree from "../components/FolderTree.svelte";
import { account, folders } from "./fixtures";

// The folder list folds each account away by its header (T-333): only the
// folded account's folders go, its header keeps its box, nothing above moves
// and the fold survives a remount.
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { ok, pageOf } = await import("./fixtures");
  return mockBindings({
    mailCachedMessages: async () =>
      ok({ messages: [], next_before: null, total: 0, from_cache: true }),
    mailMessages: async () => pageOf([]),
  } as never);
});

const FOLD_KEY = "zephium.mail.folders.v1";

const second: MailAccountV1 = {
  ...account,
  id: "acc-2",
  display_name: "Personal",
  email: "me@example.net",
  colour: "#d43b6f",
};

const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) };
};

const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

function storeWith(accounts: MailAccountV1[], lists: MailFolderV1[][] = []) {
  const store = new MailStore();
  store.accounts = accounts;
  store.folders = Object.fromEntries(accounts.map((a, i) => [a.id, lists[i] ?? folders]));
  return store;
}

async function mount(store: MailStore) {
  const screen = await render(FolderTree, { store, ondropmessages: () => {} });
  screen.container.style.cssText = "display:grid;inline-size:232px;block-size:640px";
  const nav = screen.container.querySelector<HTMLElement>("nav.tree")!;
  const toggles = () => [...nav.querySelectorAll<HTMLButtonElement>(".account-toggle")];
  const listOf = (toggle: HTMLButtonElement) =>
    document.getElementById(toggle.getAttribute("aria-controls")!)!;
  const visibleFolders = (toggle: HTMLButtonElement) =>
    [...listOf(toggle).querySelectorAll<HTMLElement>(".folder")].filter(
      (el) => el.getBoundingClientRect().height > 0,
    ).length;
  return { screen, nav, toggles, listOf, visibleFolders };
}

function resetFold() {
  folderFold.collapsed.clear();
  folderFold.labelsOpen.clear();
  try {
    localStorage.removeItem(FOLD_KEY);
  } catch {
    // No storage: nothing to clear.
  }
}

beforeEach(async () => {
  await page.viewport(1000, 800);
  resetFold();
});

afterEach(async () => {
  resetFold();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

test("collapsing an account hides only its folders and moves nothing above it", async () => {
  const { screen, nav, toggles, listOf, visibleFolders } = await mount(storeWith([account, second]));
  await frame();
  const [work, personal] = toggles();
  const allInboxes = nav.firstElementChild as HTMLElement;
  expect(allInboxes.textContent).toContain(m.mail_all_inboxes());
  expect(work!.getAttribute("aria-expanded")).toBe("true");
  expect(work!.getAttribute("aria-label")).toBe(m.mail_account_collapse({ name: "Work" }));
  expect(visibleFolders(work!)).toBe(folders.length);

  const before = {
    nav: rect(nav),
    all: rect(allInboxes),
    work: rect(work!),
    personal: rect(personal!),
  };

  work!.click();
  await frame();
  // During: the first frame already holds the final geometry.
  expect(rect(nav)).toEqual(before.nav);
  expect(rect(allInboxes)).toEqual(before.all);
  expect(rect(work!)).toEqual(before.work);
  await new Promise((done) => setTimeout(done, 250));

  expect(work!.getAttribute("aria-expanded")).toBe("false");
  expect(work!.getAttribute("aria-label")).toBe(m.mail_account_expand({ name: "Work" }));
  expect(listOf(work!).hidden).toBe(true);
  expect(visibleFolders(work!)).toBe(0);
  expect(visibleFolders(personal!)).toBe(folders.length);
  expect(personal!.getAttribute("aria-expanded")).toBe("true");
  // After: the container, All inboxes and the folded header keep their boxes;
  // the next header only moves up, at its own size.
  expect(rect(nav)).toEqual(before.nav);
  expect(rect(allInboxes)).toEqual(before.all);
  expect(rect(work!)).toEqual(before.work);
  const moved = rect(personal!);
  expect(moved.y).toBeLessThan(before.personal.y);
  expect({ ...moved, y: 0 }).toEqual({ ...before.personal, y: 0 });
  expect(nav.firstElementChild).toBe(allInboxes);

  work!.click();
  await frame();
  expect(rect(personal!)).toEqual(before.personal);
  expect(visibleFolders(work!)).toBe(folders.length);
  await screen.unmount();
});

test("the fold is saved and comes back after a remount", async () => {
  const store = storeWith([account, second]);
  const first = await mount(store);
  await frame();
  first.toggles()[1]!.click();
  await frame();
  expect(JSON.parse(localStorage.getItem(FOLD_KEY) ?? "{}")).toMatchObject({
    collapsed: ["acc-2"],
  });
  await first.screen.unmount();

  const again = await mount(store);
  await frame();
  const [work, personal] = again.toggles();
  expect(work!.getAttribute("aria-expanded")).toBe("true");
  expect(personal!.getAttribute("aria-expanded")).toBe("false");
  expect(again.visibleFolders(personal!)).toBe(0);
  expect(again.visibleFolders(work!)).toBe(folders.length);
  expect((again.nav.firstElementChild as HTMLElement).textContent).toContain(
    m.mail_all_inboxes(),
  );
  await again.screen.unmount();
});

const long: Record<string, string> = {
  de: "Geschäftskorrespondenz der Buchhaltungsabteilung Süddeutschland",
  ru: "Корпоративная переписка бухгалтерского отдела Северо-Западного округа",
};

test("long German and Russian names stay in the header box in dark and light", async () => {
  const colours: Record<string, string> = {};
  for (const locale of ["de", "ru"]) {
    for (const look of ["dark", "light"]) {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = look;
      const named = { ...account, display_name: long[locale]! };
      const { screen, nav, toggles } = await mount(storeWith([named, second]));
      await frame();
      const tag = `${locale}/${look}`;
      const [toggle] = toggles();
      expect(toggle!.getAttribute("aria-label"), tag).toBe(
        m.mail_account_collapse({ name: named.display_name }),
      );
      expect(toggle!.getAttribute("aria-label"), tag).not.toBe(`Collapse ${named.display_name}`);
      const box = rect(nav);
      const open = rect(toggle!);
      expect(open.x, tag).toBeGreaterThanOrEqual(box.x);
      expect(open.x + open.width, tag).toBeLessThanOrEqual(box.x + box.width);
      const who = toggle!.querySelector<HTMLElement>(".who")!;
      const whoBox = rect(who);
      expect(whoBox.x + whoBox.width, tag).toBeLessThanOrEqual(open.x + open.width);
      // The name is cut with an ellipsis, never spilled.
      expect(who.scrollWidth, tag).toBeGreaterThan(who.clientWidth);
      expect(getComputedStyle(who).textOverflow, tag).toBe("ellipsis");

      toggle!.click();
      await frame();
      expect(rect(toggle!), tag).toEqual(open);
      expect(toggle!.getAttribute("aria-label"), tag).toBe(
        m.mail_account_expand({ name: named.display_name }),
      );
      expect(rect(nav), tag).toEqual(box);
      colours[tag] = getComputedStyle(toggle!).color;
      toggle!.click();
      await screen.unmount();
      resetFold();
    }
  }
  expect(colours["de/dark"]).not.toBe(colours["de/light"]);
  expect(colours["ru/dark"]).not.toBe(colours["ru/light"]);
});

test("the headers work with the keyboard alone and focus stays visible and inside", async () => {
  const { screen, nav, toggles, visibleFolders } = await mount(storeWith([account, second]));
  await frame();
  const [work, personal] = toggles();
  const allInboxes = nav.firstElementChild as HTMLButtonElement;
  allInboxes.focus();
  const focused = () => document.activeElement as HTMLElement;
  const inside = () => expect(nav.contains(focused())).toBe(true);

  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(work);
  expect(focused().matches(":focus-visible")).toBe(true);
  const box = rect(work!);

  await userEvent.keyboard("{Enter}");
  expect(work!.getAttribute("aria-expanded")).toBe("false");
  expect(focused()).toBe(work);
  expect(rect(work!)).toEqual(box);

  // The folded account's folders leave the tab order.
  await userEvent.keyboard("{Tab}");
  expect(focused()).toBe(personal);
  await userEvent.keyboard(" ");
  expect(personal!.getAttribute("aria-expanded")).toBe("false");
  expect(visibleFolders(personal!)).toBe(0);

  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(focused()).toBe(work);
  expect(focused().matches(":focus-visible")).toBe(true);
  await userEvent.keyboard("{Enter}");
  expect(work!.getAttribute("aria-expanded")).toBe("true");

  // Escape and arrows change nothing and keep focus where it was.
  await userEvent.keyboard("{Escape}");
  await userEvent.keyboard("{ArrowDown}");
  await userEvent.keyboard("{ArrowUp}");
  expect(focused()).toBe(work);
  inside();
  expect(work!.getAttribute("aria-expanded")).toBe("true");
  expect(personal!.getAttribute("aria-expanded")).toBe("false");

  await userEvent.keyboard("{Tab}");
  inside();
  expect(focused().classList.contains("folder")).toBe(true);
  await screen.unmount();
});
