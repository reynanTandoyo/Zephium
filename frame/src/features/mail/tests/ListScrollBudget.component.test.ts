import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { tick } from "svelte";
import "$styles/global.css";
import { MailStore } from "$domain/mail";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MessageList from "../components/MessageList.svelte";
import { account, message } from "./fixtures";

// The numbers of MAIL_PERF_BUDGETS (domain/mail/tests/perf-budgets.ts): listRows
// and listScrollFrameMs. Browser tests have no process.env, so the slack is the
// default of mail-perf.
const LIST_ROWS = 10_000;
const LIST_SCROLL_FRAME_MS = 16;
const SLACK = 3;
const ROW_CAP = 80;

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
const scroller = () => document.querySelector<HTMLElement>(".scroll")!;
const indexOf = (row: HTMLElement) =>
  Number((row.closest("li") as HTMLElement).dataset.virtualIndex);

/** Moves the list to `top` the way a wheel or a scrollbar does: one scroll event, then the frame. */
async function scrollTo(top: number) {
  scroller().scrollTop = top;
  scroller().dispatchEvent(new Event("scroll"));
  await tick();
  await frame();
}

async function waitForRows() {
  await vi.waitFor(() => expect(rows().length).toBeGreaterThan(0));
}

/** The list sits in a bounded panel, as in the app, so its scroller can overflow. */
async function boundList() {
  list().style.blockSize = "480px";
  await tick();
  await frame();
}

test("10000 rows scroll in 100 steps within the frame budget, stay under 80 rendered rows and keep every row's box", async () => {
  render(MessageList, { store: storeWith(LIST_ROWS), onopen: vi.fn() });
  await waitForRows();
  await boundList();
  const before = { list: rect(list()), scroller: rect(scroller()), first: rect(rows()[0]!) };
  const total = scroller().scrollHeight - scroller().clientHeight;
  expect(total).toBeGreaterThan(100_000);

  const samples: number[] = [];
  for (let step = 0; step < 100; step++) {
    const top = Math.round((total * step) / 99);
    const started = performance.now();
    scroller().scrollTop = top;
    scroller().dispatchEvent(new Event("scroll"));
    await tick();
    samples.push(performance.now() - started);
    await frame();

    // The container never moves while the window changes inside it.
    expect(rect(list())).toEqual(before.list);
    expect(rect(scroller())).toEqual(before.scroller);
    expect(rows().length).toBeLessThanOrEqual(ROW_CAP);
    for (const row of rows()) {
      const box = rect(row);
      expect(box.x).toBe(before.first.x);
      expect(box.width).toBe(before.first.width);
      expect(box.height).toBe(before.first.height);
    }
  }

  // The last step really showed the end of the folder, not the top again.
  expect(indexOf(rows()[0]!)).toBeGreaterThan(LIST_ROWS - 200);
  samples.sort((a, b) => a - b);
  const median = samples[Math.floor(samples.length / 2)]!;
  const budget = LIST_SCROLL_FRAME_MS * SLACK;
  expect(median, `median scroll step ${median.toFixed(2)} ms, budget ${budget} ms`).toBeLessThan(
    budget,
  );
});

test("German and Russian labels keep every row the same size while the list scrolls", async () => {
  const german = (uid: number) =>
    `Eine sehr lange Betreffzeile für die Nachricht Nummer ${uid} mit viel zusätzlichem Text`;
  const russian = (uid: number) =>
    `Очень длинная тема письма номер ${uid} с дополнительным текстом для проверки строк`;
  render(MessageList, {
    store: storeWith(400, (uid) => (uid % 2 ? german(uid) : russian(uid))),
    onopen: vi.fn(),
  });
  await waitForRows();
  await boundList();
  const englishRow = rect(rows()[0]!);

  for (const locale of ["de", "ru"]) {
    await applyLanguage(locale);
    for (const top of [0, 6_000, 12_000]) {
      await scrollTo(top);
      const outer = rect(list());
      for (const row of rows()) {
        const box = rect(row);
        expect(box.width).toBe(englishRow.width);
        expect(box.height).toBe(englishRow.height);
        expect(box.x + box.width).toBeLessThanOrEqual(outer.x + outer.width);
        for (const el of row.querySelectorAll<HTMLElement>(".from, .subject, .snippet")) {
          expect(el.getBoundingClientRect().right).toBeLessThanOrEqual(
            row.getBoundingClientRect().right + 0.5,
          );
          if (el.scrollWidth > el.clientWidth) {
            expect(getComputedStyle(el).textOverflow).toBe("ellipsis");
          }
        }
      }
    }
  }
});

test("dark and light themes leave the list and its rows where they are while it scrolls", async () => {
  render(MessageList, { store: storeWith(400), onopen: vi.fn() });
  await waitForRows();
  await boundList();
  for (const theme of ["dark", "light"]) {
    document.documentElement.dataset.theme = theme;
    await tick();
    await frame();
    const outer = rect(list());
    const inner = rect(scroller());
    const size = rect(rows()[0]!);
    for (const top of [0, 3_000, 9_000]) {
      await scrollTo(top);
      expect(rect(list())).toEqual(outer);
      expect(rect(scroller())).toEqual(inner);
      expect(rect(rows()[0]!)).toMatchObject({ width: size.width, height: size.height });
    }
  }
});

test("keyboard: Tab reaches the list, Shift+arrows walk past the rendered window with focus visible, Escape keeps focus on the row", async () => {
  const onopen = vi.fn();
  render(MessageList, { store: storeWith(400), onopen });
  await waitForRows();
  await boundList();
  const outer = rect(list());

  // The quick filter chips (DEC-056) come first in the tab order, then the rows.
  for (let step = 0; step < 8 && !rows().includes(document.activeElement as HTMLElement); step++) {
    await userEvent.keyboard("{Tab}");
  }
  expect(document.activeElement).toBe(rows()[0]);
  // The list moves focus with Shift+arrows only; a plain arrow is left alone.
  for (let step = 0; step < 30; step++) await userEvent.keyboard("{Shift>}{ArrowDown}{/Shift}");

  const focused = document.activeElement as HTMLElement;
  expect(list().contains(focused)).toBe(true);
  expect(indexOf(focused)).toBe(30);
  expect(getComputedStyle(focused).outlineStyle).toBe("solid");
  expect(scroller().scrollTop).toBeGreaterThan(0);
  expect(rect(list())).toEqual(outer);

  // Arrows only move focus; they never open mail. Escape keeps focus on its row.
  await userEvent.keyboard("{Escape}");
  expect(document.activeElement).toBe(focused);
  expect(list().contains(document.activeElement)).toBe(true);
  expect(onopen).not.toHaveBeenCalled();
});
