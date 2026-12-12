// T-760: the offline banner shows only for an unreachable server; a source
// that failed while the others answered is said as a partial list.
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
    listState: "ready",
    listError: null,
    searching: true,
    loadingMore: false,
    hasMore: false,
    account: () => account,
    isPending: () => false,
    selected: new Set<string>(),
    loadList: vi.fn(),
    loadMore: vi.fn(),
    ...over,
  }) as unknown as MailStore;

const offlineText = () => m.mail_offline_cache();
const partialPrefix = () => m.mail_list_partial({ reason: "" }).trim();

test("a search whose servers all answered shows no banner", async () => {
  render(MessageList, { store: makeStore({}), onopen: vi.fn() });
  await expect.element(page.getByText(m.mail_search_empty())).toBeVisible();
  expect(document.body.textContent).not.toContain(offlineText());
  expect(document.querySelector(".banner")).toBeNull();
});

test("a source that failed while others answered says so, and not offline", async () => {
  render(MessageList, {
    store: makeStore({ listError: "server_rejected" }),
    onopen: vi.fn(),
  });
  await expect.element(page.getByText(partialPrefix())).toBeVisible();
  expect(document.querySelector(".banner")?.getAttribute("role")).toBe("status");
  expect(document.body.textContent).not.toContain(offlineText());
});

test("saved messages shown because the server cannot be reached say offline", async () => {
  render(MessageList, {
    store: makeStore({ fromCache: true, listError: "offline" }),
    onopen: vi.fn(),
  });
  await expect.element(page.getByText(offlineText())).toBeVisible();
  expect(document.body.textContent).not.toContain(partialPrefix());
});
