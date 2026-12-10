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
// and the fold survives a remount. Gmail labels sit under one Labels row
// after the system folders (T-334).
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

// Document coordinates: a page scroll (focus moving into view) is no move.
const rect = (el: Element) => {
  const { x, y, width, height } = el.getBoundingClientRect();
  return {
    x: Math.round(x + window.scrollX),
    y: Math.round(y + window.scrollY),
    width: Math.round(width),
    height: Math.round(height),
  };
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
  const { screen, nav, toggles, listOf, visibleFolders } = await mount(
    storeWith([account, second]),
  );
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
  expect((again.nav.firstElementChild as HTMLElement).textContent).toContain(m.mail_all_inboxes());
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
      screen.container.remove();
      resetFold();
    }
  }
  expect(colours["de/dark"]).not.toBe(colours["de/light"]);
  expect(colours["ru/dark"]).not.toBe(colours["ru/light"]);
});

function press(target: Element, x: number, y: number) {
  target.dispatchEvent(
    new PointerEvent("pointerdown", { bubbles: true, button: 0, clientX: x, clientY: y }),
  );
}
function moveTo(x: number, y: number) {
  window.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x, clientY: y }));
}
function release(x: number, y: number) {
  window.dispatchEvent(new PointerEvent("pointerup", { bubbles: true, clientX: x, clientY: y }));
}

test("dragging an account header onto another saves the new order once, without toggling the fold", async () => {
  const store = storeWith([account, second]);
  const placeSpy = vi.spyOn(store, "placeAccount").mockResolvedValue(true);
  const { toggles } = await mount(store);
  const [firstToggle, secondToggle] = toggles();
  const from = rect(firstToggle!);
  const to = rect(secondToggle!);

  press(firstToggle!, from.x + 12, from.y + from.height / 2);
  moveTo(to.x + 12, to.y + to.height / 2);
  release(to.x + 12, to.y + to.height / 2);
  firstToggle!.dispatchEvent(new MouseEvent("click", { bubbles: true }));

  await vi.waitFor(() => expect(placeSpy).toHaveBeenCalledExactlyOnceWith(account.id, 1));
  expect(folderFold.isCollapsed(account.id)).toBe(false);
});

test("after a drag that ends over another header, the next header click still folds", async () => {
  const store = storeWith([account, second]);
  vi.spyOn(store, "placeAccount").mockResolvedValue(true);
  const { toggles } = await mount(store);
  const [firstToggle, secondToggle] = toggles();
  const from = rect(firstToggle!);
  const to = rect(secondToggle!);

  press(firstToggle!, from.x + 12, from.y + from.height / 2);
  moveTo(to.x + 12, to.y + to.height / 2);
  release(to.x + 12, to.y + to.height / 2);
  // No click reaches the first header: the pointer was released over the second.
  await new Promise((done) => setTimeout(done, 10));

  press(firstToggle!, from.x + 12, from.y + from.height / 2);
  release(from.x + 12, from.y + from.height / 2);
  firstToggle!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  expect(folderFold.isCollapsed(account.id)).toBe(true);
});

test("Escape during an account drag cancels it and saves nothing", async () => {
  const store = storeWith([account, second]);
  const placeSpy = vi.spyOn(store, "placeAccount").mockResolvedValue(true);
  const { toggles } = await mount(store);
  const [firstToggle, secondToggle] = toggles();
  const from = rect(firstToggle!);
  const to = rect(secondToggle!);

  press(firstToggle!, from.x + 12, from.y + from.height / 2);
  moveTo(to.x + 12, to.y + to.height / 2);
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  release(to.x + 12, to.y + to.height / 2);

  await new Promise((done) => setTimeout(done, 10));
  expect(placeSpy).not.toHaveBeenCalled();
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

// --- Labels (T-334) -------------------------------------------------------

const gmailFolder = (path: string, role: MailFolderV1["role"], unread = 0): MailFolderV1 => ({
  path,
  name: path.split("/").pop()!,
  delimiter: "/",
  role,
  unread,
  total: unread,
  selectable: true,
  counts_known: true,
});

const gmail: MailFolderV1[] = [
  gmailFolder("INBOX", "inbox", 2),
  gmailFolder("[Gmail]/Drafts", "drafts"),
  gmailFolder("[Gmail]/Sent Mail", "sent"),
  gmailFolder("[Gmail]/All Mail", "archive"),
  gmailFolder("[Gmail]/Spam", "junk"),
  gmailFolder("[Gmail]/Trash", "trash"),
  ...Array.from({ length: 12 }, (_, i) => gmailFolder(`Label ${i + 1}`, "other", i < 3 ? 1 : 0)),
];

function labelsOf(nav: HTMLElement) {
  const toggle = nav.querySelector<HTMLButtonElement>(".labels-toggle")!;
  const list = document.getElementById(toggle.getAttribute("aria-controls")!)!;
  const shown = () =>
    [...list.querySelectorAll<HTMLElement>(".folder")].filter(
      (el) => el.getBoundingClientRect().height > 0,
    ).length;
  return { toggle, list, shown };
}

test("Gmail labels are folded under one Labels row and open without moving what is above", async () => {
  const { screen, nav, toggles } = await mount(storeWith([account, second], [gmail, folders]));
  await frame();
  const { toggle, list, shown } = labelsOf(nav);
  expect(nav.querySelectorAll(".labels-toggle")).toHaveLength(1);
  expect(toggle.textContent).toContain(m.mail_labels_group());
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
  expect(list.hidden).toBe(true);
  expect(shown()).toBe(0);
  // The unread mail of the hidden labels shows on the row.
  expect(toggle.querySelector(".count")?.textContent).toBe("3");
  // The six system folders come first, before the Labels row.
  const rows = [...toggles()[0]!.closest("section")!.querySelectorAll<HTMLElement>(".folder")];
  expect(rows.indexOf(toggle)).toBe(6);

  const firstSystem = rows[0]!;
  const before = {
    nav: rect(nav),
    toggle: rect(toggle),
    system: rect(firstSystem),
    next: rect(toggles()[1]!),
  };
  toggle.click();
  await frame();
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect(shown()).toBe(12);
  expect(toggle.querySelector(".count")).toBeNull();
  expect(rect(nav)).toEqual(before.nav);
  expect(rect(toggle)).toEqual(before.toggle);
  expect(rect(firstSystem)).toEqual(before.system);
  const next = rect(toggles()[1]!);
  expect(next.y).toBeGreaterThan(before.next.y);
  expect({ ...next, y: 0 }).toEqual({ ...before.next, y: 0 });
  expect(folderFold.isLabelsOpen(account.id)).toBe(true);

  toggle.click();
  await frame();
  expect(shown()).toBe(0);
  expect(rect(toggles()[1]!)).toEqual(before.next);
  await screen.unmount();
});

test("a selected label keeps the group open and an account without labels has no Labels row", async () => {
  const store = storeWith([account, second], [gmail, folders]);
  const { screen, nav } = await mount(store);
  await frame();
  // Only the Gmail account has a Labels row.
  expect(nav.querySelectorAll(".labels-toggle")).toHaveLength(1);
  const { toggle, shown } = labelsOf(nav);
  expect(shown()).toBe(0);

  store.selection = { account: account.id, folder: "Label 7" };
  await frame();
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect(toggle.getAttribute("aria-disabled")).toBe("true");
  expect(shown()).toBe(12);
  const selected = nav.querySelector<HTMLElement>('[aria-current="page"]')!;
  expect(selected.textContent).toContain("Label 7");
  expect(selected.getBoundingClientRect().height).toBeGreaterThan(0);

  // Clicking cannot hide the selected label.
  toggle.click();
  await frame();
  expect(shown()).toBe(12);
  expect(folderFold.isLabelsOpen(account.id)).toBe(false);

  store.selection = { account: account.id, folder: "INBOX" };
  await frame();
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
  expect(toggle.hasAttribute("aria-disabled")).toBe(false);
  expect(shown()).toBe(0);
  await screen.unmount();
});

test("the Labels row fits in German and Russian, in dark and light, and works by keyboard", async () => {
  const colours: Record<string, string> = {};
  for (const locale of ["de", "ru"]) {
    for (const look of ["dark", "light"]) {
      await applyLanguage(locale);
      document.documentElement.dataset.theme = look;
      const tag = `${locale}/${look}`;
      const { screen, nav, toggles } = await mount(storeWith([account, second], [gmail, folders]));
      await frame();
      const { toggle, shown } = labelsOf(nav);
      expect(toggle.textContent, tag).toContain(m.mail_labels_group());
      const box = rect(nav);
      const row = rect(toggle);
      expect(row.x, tag).toBeGreaterThanOrEqual(box.x);
      expect(row.x + row.width, tag).toBeLessThanOrEqual(box.x + box.width);
      const name = toggle.querySelector<HTMLElement>(".name")!;
      const nameBox = rect(name);
      expect(nameBox.x + nameBox.width, tag).toBeLessThanOrEqual(row.x + row.width);
      expect(
        name.scrollWidth <= name.clientWidth || getComputedStyle(name).textOverflow === "ellipsis",
        tag,
      ).toBe(true);
      colours[tag] = getComputedStyle(toggle).color;

      // Keyboard alone: Tab reaches the row after the six system folders.
      toggles()[0]!.focus();
      for (let i = 0; i < 7; i++) await userEvent.keyboard("{Tab}");
      expect(document.activeElement, tag).toBe(toggle);
      expect(toggle.matches(":focus-visible"), tag).toBe(true);
      await userEvent.keyboard("{Enter}");
      expect(shown(), tag).toBe(12);
      expect(rect(toggle), tag).toEqual(row);
      await userEvent.keyboard(" ");
      expect(shown(), tag).toBe(0);
      await userEvent.keyboard("{Escape}");
      await userEvent.keyboard("{ArrowDown}");
      expect(document.activeElement, tag).toBe(toggle);
      await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
      expect(nav.contains(document.activeElement), tag).toBe(true);
      expect(rect(nav), tag).toEqual(box);
      await screen.unmount();
      screen.container.remove();
      resetFold();
    }
  }
  expect(colours["de/dark"]).not.toBe(colours["de/light"]);
  expect(colours["ru/dark"]).not.toBe(colours["ru/light"]);
});
