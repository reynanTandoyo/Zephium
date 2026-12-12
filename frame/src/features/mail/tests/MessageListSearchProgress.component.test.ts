// T-777: a server search says it is still reading folders in a slot that is
// always there, so the filter row and the list below never move (DEC-022).
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { ALL_INBOXES, emptySearchFilter, type MailStore } from "$domain/mail";
import * as m from "$shared/i18n/messages";
import MessageList from "../components/MessageList.svelte";
import { account } from "./fixtures";

const makeStore = (over: Partial<MailStore>): MailStore =>
  ({
    accounts: [account],
    threads: [],
    searchFilter: emptySearchFilter(),
    selection: { account: ALL_INBOXES, folder: "INBOX" },
    open: null,
    fromCache: false,
    listState: "loading",
    listError: null,
    searching: true,
    searchProgress: null,
    canSaveSearch: true,
    loadingMore: false,
    hasMore: false,
    account: () => account,
    isPending: () => false,
    selected: new Set<string>(),
    loadList: vi.fn(),
    loadMore: vi.fn(),
    ...over,
  }) as unknown as MailStore;

const geometry = () => {
  const filters = document.querySelector(".filters")!.getBoundingClientRect();
  const save = document.querySelector(".save-search")!.getBoundingClientRect();
  return { height: filters.height, top: filters.bottom, save: save.left };
};

test("a running search says how many folders answered", async () => {
  render(MessageList, {
    store: makeStore({ searchProgress: { done: 3, total: 12 } }),
    onopen: vi.fn(),
    onsavesearch: vi.fn(),
  });
  await expect
    .element(page.getByText(m.mail_search_progress({ done: 3, total: 12 })))
    .toBeVisible();
  expect(document.querySelector(".search-progress")?.getAttribute("role")).toBe("status");
});

test("the progress slot is there while idle and the row keeps its size (DEC-022)", async () => {
  const idle = await render(MessageList, {
    store: makeStore({ searchProgress: null }),
    onopen: vi.fn(),
    onsavesearch: vi.fn(),
  });
  await expect.element(page.getByText(m.mail_loading())).toBeVisible();
  const slot = document.querySelector(".search-progress");
  expect(slot).not.toBeNull();
  expect(slot?.textContent?.trim()).toBe("");
  const before = geometry();
  idle.unmount();

  render(MessageList, {
    store: makeStore({ searchProgress: { done: 11, total: 12 } }),
    onopen: vi.fn(),
    onsavesearch: vi.fn(),
  });
  await expect
    .element(page.getByText(m.mail_search_progress({ done: 11, total: 12 })))
    .toBeVisible();
  expect(geometry()).toEqual(before);
});
