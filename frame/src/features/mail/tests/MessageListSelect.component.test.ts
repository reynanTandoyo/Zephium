import { afterEach, expect, onTestFinished, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { tick } from "svelte";
import "$styles/global.css";
import { MailStore } from "$domain/mail";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MessageList from "../components/MessageList.svelte";
import { account, message } from "./fixtures";

afterEach(async () => {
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

const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** A real store holding `count` read conversations in the inbox, newest first. */
function storeWith(count: number, subject = (uid: number) => `Subject ${uid}`): MailStore {
  const store = new MailStore();
  store.accounts = [account];
  store.selection = { account: account.id, folder: "INBOX" };
  store.listState = "ready";
  store.rows = Array.from({ length: count }, (_, index) => {
    const uid = index + 1;
    return {
      key: `${account.id}:INBOX:${uid}`,
      account: account.id,
      folder: "INBOX",
      message: message(uid, { subject: subject(uid) }),
    };
  });
  return store;
}

const rows = () => [...document.querySelectorAll<HTMLElement>("button.row")];
const list = () => document.querySelector<HTMLElement>(".list")!;
const chosenSubjects = () =>
  [...document.querySelectorAll<HTMLElement>('li[aria-selected="true"] .subject')].map((el) =>
    el.textContent?.trim(),
  );

/** A mouse click on row `uid` (1-based) with modifier keys; a real press also focuses the row. */
function click(uid: number, modifiers: MouseEventInit = {}) {
  const row = rows()[uid - 1]!;
  row.focus();
  row.dispatchEvent(new MouseEvent("click", { bubbles: true, ...modifiers }));
}

test("a plain click opens and chooses one row, Ctrl or Cmd click adds or removes, Shift click takes a range", async () => {
  const onopen = vi.fn();
  render(MessageList, { store: storeWith(5), onopen });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  expect(document.querySelector('ul[role="listbox"]')?.getAttribute("aria-multiselectable")).toBe(
    "true",
  );

  click(2);
  await tick();
  expect(onopen).toHaveBeenCalledTimes(1);
  expect(chosenSubjects()).toEqual(["Subject 2"]);

  click(4, { ctrlKey: true });
  await tick();
  expect(onopen).toHaveBeenCalledTimes(1);
  expect(chosenSubjects()).toEqual(["Subject 2", "Subject 4"]);

  click(2, { metaKey: true });
  await tick();
  expect(chosenSubjects()).toEqual(["Subject 4"]);

  // The last click (Ctrl) set the anchor on row 2, so Shift takes 1 to 2.
  click(1, { shiftKey: true });
  await tick();
  expect(chosenSubjects()).toEqual(["Subject 1", "Subject 2"]);
  expect(onopen).toHaveBeenCalledTimes(1);
});

test("keyboard: Shift+arrows grow and shrink the range, Ctrl+A chooses all, Escape clears, arrows never open mail", async () => {
  const onopen = vi.fn();
  render(MessageList, { store: storeWith(5), onopen });
  await expect.element(page.getByText("Subject 1")).toBeVisible();

  rows()[0]!.focus();
  await userEvent.keyboard("{Shift>}{ArrowDown}{ArrowDown}{/Shift}");
  expect(chosenSubjects()).toEqual(["Subject 1", "Subject 2", "Subject 3"]);
  expect(document.activeElement).toBe(rows()[2]);

  await userEvent.keyboard("{Shift>}{ArrowUp}{/Shift}");
  expect(chosenSubjects()).toEqual(["Subject 1", "Subject 2"]);
  expect(document.activeElement).toBe(rows()[1]);

  await userEvent.keyboard("{Control>}a{/Control}");
  expect(chosenSubjects()).toHaveLength(5);

  await userEvent.keyboard("{Escape}");
  expect(chosenSubjects()).toEqual([]);
  expect(onopen).not.toHaveBeenCalled();
});

test("keyboard only: Tab, Enter, Space and Shift+Tab choose rows and keep focus visible inside the list", async () => {
  const onopen = vi.fn();
  render(MessageList, { store: storeWith(3), onopen });
  await expect.element(page.getByText("Subject 1")).toBeVisible();

  const filters = document.querySelectorAll<HTMLButtonElement>(".filters button");
  filters[filters.length - 1]?.focus();
  await userEvent.keyboard("{Tab}");
  expect(document.activeElement).toBe(rows()[0]);
  expect(getComputedStyle(rows()[0]!).outlineStyle).toBe("solid");

  await userEvent.keyboard("{Enter}");
  expect(onopen).toHaveBeenCalledTimes(1);
  expect(chosenSubjects()).toEqual(["Subject 1"]);

  await userEvent.keyboard("{Tab}");
  expect(document.activeElement).toBe(rows()[1]);
  await userEvent.keyboard(" ");
  expect(onopen).toHaveBeenCalledTimes(2);
  expect(chosenSubjects()).toEqual(["Subject 2"]);

  await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
  expect(document.activeElement).toBe(rows()[0]);
  expect(list().contains(document.activeElement)).toBe(true);
  expect(getComputedStyle(rows()[0]!).outlineStyle).toBe("solid");

  await userEvent.keyboard("{Escape}");
  expect(chosenSubjects()).toEqual([]);
  expect(document.activeElement).toBe(rows()[0]);
});

test("choosing rows by mouse and keyboard moves no row and resizes nothing, in every step", async () => {
  render(MessageList, { store: storeWith(4), onopen: vi.fn() });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  const scroller = document.querySelector<HTMLElement>(".scroll")!;
  const before = { list: rect(list()), scroller: rect(scroller), rows: rows().map(rect) };

  click(2);
  await frame();
  expect(rect(list())).toEqual(before.list);
  expect(rect(scroller)).toEqual(before.scroller);
  expect(rows().map(rect)).toEqual(before.rows);

  click(4, { ctrlKey: true });
  await frame();
  expect(rows().map(rect)).toEqual(before.rows);

  click(1, { shiftKey: true });
  await frame();
  expect(rows().map(rect)).toEqual(before.rows);

  rows()[0]!.focus();
  await userEvent.keyboard("{Control>}a{/Control}");
  await frame();
  expect(rect(list())).toEqual(before.list);
  expect(rows().map(rect)).toEqual(before.rows);

  await userEvent.keyboard("{Escape}");
  await frame();
  expect(rect(list())).toEqual(before.list);
  expect(rows().map(rect)).toEqual(before.rows);
});

test("dragging a chosen row carries every chosen conversation", async () => {
  render(MessageList, { store: storeWith(5), onopen: vi.fn() });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  click(2, { ctrlKey: true });
  click(4, { ctrlKey: true });
  await tick();
  const before = rows().map(rect);

  const chosen = new DataTransfer();
  rows()[3]!.dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: chosen }));
  const carried = JSON.parse(chosen.getData("application/x-zephium-mail")) as string[];
  expect([...carried].sort()).toEqual([`${account.id}:INBOX:2`, `${account.id}:INBOX:4`]);
  // The drag moves no row and changes no choice.
  expect(rows().map(rect)).toEqual(before);
  expect(chosenSubjects()).toEqual(["Subject 2", "Subject 4"]);

  const plain = new DataTransfer();
  rows()[0]!.dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: plain }));
  expect(JSON.parse(plain.getData("application/x-zephium-mail"))).toEqual([
    `${account.id}:INBOX:1`,
  ]);
});

test("in German and Russian chosen rows keep their size and every label fits or ends in an ellipsis", async () => {
  const long = (uid: number) =>
    `Eine sehr lange Betreffzeile für die Nachricht Nummer ${uid} mit viel zusätzlichem Text`;
  render(MessageList, { store: storeWith(3, long), onopen: vi.fn() });
  await expect.element(page.getByText("Eine sehr lange", { exact: false }).first()).toBeVisible();
  const englishWidth = rect(rows()[0]!).width;

  for (const locale of ["de", "ru"]) {
    await applyLanguage(locale);
    click(1);
    click(2, { ctrlKey: true });
    await frame();
    const outer = rect(list());
    for (const row of rows()) {
      expect(rect(row).width).toBe(englishWidth);
      expect(rect(row).x + rect(row).width).toBeLessThanOrEqual(outer.x + outer.width);
      for (const el of row.querySelectorAll<HTMLElement>(".from, .subject, .snippet")) {
        const box = el.getBoundingClientRect();
        expect(box.right).toBeLessThanOrEqual(row.getBoundingClientRect().right + 0.5);
        if (el.scrollWidth > el.clientWidth) {
          expect(getComputedStyle(el).textOverflow).toBe("ellipsis");
        }
      }
    }
    expect(chosenSubjects()).toHaveLength(2);
    await userEvent.keyboard("{Escape}");
  }
});

test("chosen rows use the same highlight in light and dark themes and nothing moves", async () => {
  render(MessageList, { store: storeWith(3), onopen: vi.fn() });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  // A pointer an earlier test left over a row would give it the hover colour.
  const empty = document.body.appendChild(document.createElement("div"));
  empty.style.cssText = "position:fixed;right:0;bottom:0;width:8px;height:8px;z-index:2147483647";
  onTestFinished(() => empty.remove());
  await userEvent.hover(empty);

  for (const theme of ["dark", "light"] as const) {
    document.documentElement.dataset.theme = theme;
    await tick();
    const geometry = rows().map(rect);
    click(1);
    click(2, { ctrlKey: true });
    await frame();
    const [first, second, third] = rows();
    const lit = getComputedStyle(first!).backgroundColor;
    expect(lit).not.toBe("rgba(0, 0, 0, 0)");
    expect(getComputedStyle(second!).backgroundColor).toBe(lit);
    expect(getComputedStyle(third!).backgroundColor).toBe("rgba(0, 0, 0, 0)");
    expect(rows().map(rect)).toEqual(geometry);
    await userEvent.keyboard("{Escape}");
    expect(chosenSubjects()).toEqual([]);
  }
});

const box = (uid: number) =>
  page.getByRole("checkbox", { name: `Select: Subject ${uid}`, exact: true });

test("ticking chooses mails without opening them, and the bar acts on all of them", async () => {
  const onopen = vi.fn();
  const onmenu = vi.fn();
  render(MessageList, { store: storeWith(5), onopen, onmenu });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  // The open mail is chosen too; the first tick starts afresh.
  click(1);
  await tick();
  onopen.mockClear();
  const places = () => rows().map(rect);
  const before = { rows: places(), filters: rect(document.querySelector(".filters")!) };

  await box(2).click();
  await box(4).click();
  expect(chosenSubjects()).toEqual(["Subject 2", "Subject 4"]);
  await expect.element(box(2)).toBeChecked();
  await expect.element(box(1)).not.toBeChecked();
  await expect.element(page.getByText("2 selected")).toBeVisible();
  expect(onopen).not.toHaveBeenCalled();
  // Nothing moved: not a row, not the filters beneath the bar (DEC-022).
  expect(places()).toEqual(before.rows);
  expect(rect(document.querySelector(".filters")!)).toEqual(before.filters);

  await page.getByRole("button", { name: "Archive", exact: true }).click();
  expect(onmenu).toHaveBeenCalledExactlyOnceWith("message.archive", expect.any(Array));
  expect(
    onmenu.mock.calls[0]![1].map((row: { message: { subject: string } }) => row.message.subject),
  ).toEqual(["Subject 2", "Subject 4"]);

  await page.getByRole("button", { name: "Select all mails loaded here" }).click();
  await expect.element(page.getByText("5 selected")).toBeVisible();
  await page.getByRole("button", { name: "End selection" }).click();
  await expect.element(page.getByText("5 selected")).not.toBeInTheDocument();
  await expect.element(page.getByRole("button", { name: "Unread", exact: true })).toBeVisible();
});

test("the last tick taken away, a plain click and Escape each end the choosing", async () => {
  render(MessageList, { store: storeWith(3), onopen: vi.fn() });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  const bar = page.getByText(/^\d selected$/u);
  await box(1).click();
  await expect.element(bar).toBeVisible();
  await box(1).click();
  await expect.element(bar).not.toBeInTheDocument();

  await box(1).click();
  click(3);
  await expect.element(bar).not.toBeInTheDocument();

  await box(2).click();
  await expect.element(bar).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect.element(bar).not.toBeInTheDocument();
});
