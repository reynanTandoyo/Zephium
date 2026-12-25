import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { emptySearchFilter, type MailStore, type MailThread } from "$domain/mail";
import type { MailFolderRoleV1 } from "$shared/ipc/bindings";
import MessageList from "../components/MessageList.svelte";
import { account, message } from "./fixtures";

const thread = (): MailThread => {
  const msg = message(1, {
    from: [{ name: "Me Myself", email: "me@example.com" }],
    to: [{ name: "Bo Recipient", email: "bo@example.org" }],
    cc: [{ name: null, email: "cy@example.org" }],
  });
  const row = { key: "acc-1:Folder:1", account: account.id, folder: "Folder", message: msg };
  return {
    key: row.key,
    subject: msg.subject,
    latest: row,
    rows: [row],
    unread: 0,
    flagged: false,
    attachments: false,
  };
};

const makeStore = (role: MailFolderRoleV1, searching: boolean): MailStore =>
  ({
    accounts: [account],
    folders: { [account.id]: [{ path: "Folder", role }] },
    threads: [thread()],
    searchFilter: emptySearchFilter(),
    selection: { account: account.id, folder: "Folder" },
    open: null,
    fromCache: false,
    listState: "ready",
    listError: null,
    searching,
    loadingMore: false,
    hasMore: false,
    account: () => account,
    isPending: () => false,
    selected: new Set<string>(),
    loadList: vi.fn(),
    loadMore: vi.fn(),
  }) as unknown as MailStore;

const cases: [MailFolderRoleV1, boolean, string][] = [
  ["sent", false, "To Bo Recipient, cy@example.org"],
  ["drafts", false, "To Bo Recipient, cy@example.org"],
  ["inbox", false, "Me Myself"],
  ["archive", false, "Me Myself"],
  ["junk", false, "Me Myself"],
  ["trash", false, "Me Myself"],
  ["other", false, "Me Myself"],
  ["sent", true, "Me Myself"],
];

test.each(cases)("a %s row (searching: %s) is named %s", async (role, searching, name) => {
  render(MessageList, { store: makeStore(role, searching), onopen: vi.fn() });
  await expect.element(page.getByText("Subject 1")).toBeVisible();
  expect(document.querySelector(".from")?.textContent).toBe(name);
});
