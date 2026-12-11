import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { ALL_INBOXES, emptySearchFilter, type MailStore, type MailThread } from "$domain/mail";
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

const makeThread = (uid: number, seen: boolean, acct = "a1"): MailThread => {
  const msg = message(uid, {
    flags: { seen, flagged: false, answered: false, draft: false, deleted: false },
  });
  const row = { key: `${acct}:INBOX:${uid}`, account: acct, folder: "INBOX", message: msg };
  return {
    key: row.key,
    subject: msg.subject,
    latest: row,
    rows: [row],
    unread: seen ? 0 : 1,
    flagged: false,
    attachments: false,
  };
};

const makeStore = (accounts: (typeof account)[], threads: MailThread[]): MailStore =>
  ({
    accounts,
    threads,
    searchFilter: emptySearchFilter(),
    selection: { account: ALL_INBOXES, folder: "INBOX" },
    open: null,
    fromCache: false,
    listState: "ready",
    listError: null,
    searching: false,
    loadingMore: false,
    hasMore: false,
    account: (id: string) => accounts.find((a) => a.id === id),
    isPending: () => false,
    selected: new Set<string>(),
    loadList: vi.fn(),
    loadMore: vi.fn(),
  }) as unknown as MailStore;

test("hides account colour stripe with one account", async () => {
  const unreadThread = makeThread(1, false, "a1");
  const readThread = makeThread(2, true, "a1");
  render(MessageList, {
    store: makeStore([account], [unreadThread, readThread]),
    onopen: vi.fn(),
  });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  const rails = [...document.querySelectorAll<HTMLElement>(".rail")];
  expect(rails.length).toBe(2);
  for (const rail of rails) {
    expect(getComputedStyle(rail).backgroundColor).toBe("rgba(0, 0, 0, 0)");
  }
});

test("shows account colour stripe with two or more accounts", async () => {
  const unreadThread = makeThread(1, false, account.id);
  const second = { ...account, id: "a2", email: "two@example.com", colour: "#2f9e6e" };
  render(MessageList, {
    store: makeStore([account, second], [unreadThread, makeThread(3, true, "a2")]),
    onopen: vi.fn(),
  });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  const multiRails = [...document.querySelectorAll<HTMLElement>(".rail")];
  expect(getComputedStyle(multiRails[0]!).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
  expect(getComputedStyle(multiRails[1]!).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
});

test("unread rows are bold with dot, read rows are normal weight and muted, with identical geometry", async () => {
  const unreadThread = makeThread(1, false, "a1");
  const readThread = makeThread(2, true, "a1");
  render(MessageList, {
    store: makeStore([account], [unreadThread, readThread]),
    onopen: vi.fn(),
  });
  await expect.element(page.getByText("Subject 1")).toBeVisible();

  for (const theme of ["dark", "light"] as const) {
    document.documentElement.dataset.theme = theme;
    for (const locale of ["en", "de", "ru"]) {
      await applyLanguage(locale);
      const rows = [...document.querySelectorAll<HTMLElement>("button.row")];
      expect(rows.length).toBe(2);
      const unreadRow = rows[0]!;
      const readRow = rows[1]!;
      expect(getComputedStyle(unreadRow.querySelector(".from")!).fontWeight).toBe("700");
      expect(getComputedStyle(unreadRow.querySelector(".subject")!).fontWeight).toBe("700");
      expect(unreadRow.querySelector(".mark")).not.toBeNull();
      // DEC-055: read rows keep a lighter hierarchy (sender 550, subject 450), always
      // clearly lighter than an unread row's 700.
      expect(Number(getComputedStyle(readRow.querySelector(".from")!).fontWeight)).toBeLessThan(
        600,
      );
      expect(Number(getComputedStyle(readRow.querySelector(".subject")!).fontWeight)).toBeLessThan(
        500,
      );
      expect(readRow.querySelector(".mark")).toBeNull();
      expect(rect(unreadRow).height).toBe(rect(readRow).height);
      expect(rect(unreadRow).width).toBe(rect(readRow).width);
      unreadRow.focus();
      expect(document.activeElement).toBe(unreadRow);
    }
  }
});
