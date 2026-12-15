// T-942: expand a conversation into its messages in the middle list.
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { tick } from "svelte";
import "$styles/global.css";
import { MailStore } from "$domain/mail";
import { applyLanguage } from "$shared/lib/locale.svelte";
import type { MailMessageV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import MessageList from "../components/MessageList.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  setFlags: vi.fn(),
  images: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSetFlags: native.setFlags,
    mailFetchRemoteImages: native.images,
  });
});

let stage: HTMLDivElement | null = null;

afterEach(async () => {
  for (const mock of Object.values(native)) mock.mockReset();
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
  stage?.remove();
  stage = null;
});

const NOW = Math.floor(Date.now() / 1000);

const threadAMsgs: MailMessageV1[] = [
  message(1, {
    subject: "Alpha thread",
    date: NOW - 3 * 3600,
    snippet: "Alpha first snippet",
    from: [{ name: "Ann Alpha", email: "ann@example.org" }],
  }),
  message(2, {
    subject: "Re: Alpha thread",
    date: NOW - 2 * 3600,
    snippet: "Alpha second snippet",
    from: [{ name: "Bob Alpha", email: "bob@example.org" }],
    in_reply_to: "<m1@x>",
    references: ["<m1@x>"],
  }),
  message(3, {
    subject: "Re: Alpha thread",
    date: NOW - 3600,
    snippet: "Alpha third snippet",
    from: [{ name: "Cy Alpha", email: "cy@example.org" }],
    in_reply_to: "<m2@x>",
    references: ["<m1@x>", "<m2@x>"],
  }),
];

const threadBMsgs: MailMessageV1[] = [
  message(10, {
    subject: "Beta thread",
    date: NOW - 5 * 3600,
    snippet: "Beta first snippet",
    from: [{ name: "Dan Beta", email: "dan@example.org" }],
  }),
  message(11, {
    subject: "Re: Beta thread",
    date: NOW - 4 * 3600,
    snippet: "Beta second snippet",
    from: [{ name: "Eve Beta", email: "eve@example.org" }],
    in_reply_to: "<m10@x>",
    references: ["<m10@x>"],
  }),
];

const soloMsg: MailMessageV1 = message(20, {
  subject: "Solo message",
  date: NOW - 6 * 3600,
  snippet: "Only one message here",
  from: [{ name: "Fay Solo", email: "fay@example.org" }],
});

function storeWithThreads(): MailStore {
  const store = new MailStore();
  store.accounts = [account];
  store.selection = { account: account.id, folder: "INBOX" };
  store.listState = "ready";
  store.rows = [...threadAMsgs, ...threadBMsgs, soloMsg].map((msg) => ({
    key: `${account.id}/INBOX/${msg.uid}`,
    account: account.id,
    folder: "INBOX",
    message: msg,
  }));
  return store;
}

const rect = (el: Element) => {
  const { width, height, x, y } = el.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

test("single-message conversation has no expand control; multi-message conversations expand newest-first and one at a time", async () => {
  const onopen = vi.fn();
  stage = document.createElement("div");
  stage.style.width = "414px";
  stage.style.height = "500px";
  stage.style.display = "grid";
  document.body.appendChild(stage);
  render(MessageList, { target: stage, props: { store: storeWithThreads(), onopen } });
  await expect.element(page.getByText("Alpha thread")).toBeVisible();

  const items = [...document.querySelectorAll<HTMLElement>("li[data-virtual-index]")];
  expect(items).toHaveLength(3);
  // Alpha (3 msgs) and Beta (2 msgs) have fold-arrow buttons; Solo (1 msg) has none.
  const toggles = items.map((li) => li.querySelector<HTMLButtonElement>("button.thread-toggle"));
  expect(toggles[0]).not.toBeNull();
  expect(toggles[0]!.textContent?.trim()).toBe("3");
  expect(toggles[0]!.getAttribute("aria-expanded")).toBe("false");
  expect(toggles[1]).not.toBeNull();
  expect(toggles[1]!.textContent?.trim()).toBe("2");
  expect(toggles[2]).toBeNull();

  const listBox = document.querySelector<HTMLElement>(".list")!;
  const listBefore = rect(listBox);
  const soloBefore = rect(items[2]!);

  // Clicking the fold-arrow expands Alpha without calling onopen.
  toggles[0]!.click();
  await tick();
  expect(onopen).not.toHaveBeenCalled();
  expect(toggles[0]!.getAttribute("aria-expanded")).toBe("true");

  const subRows = [...items[0]!.querySelectorAll<HTMLButtonElement>("button.sub-row")];
  expect(subRows).toHaveLength(3);
  // Newest stays on top.
  expect(subRows.map((btn) => btn.querySelector(".sub-from")?.textContent?.trim())).toEqual([
    "Cy Alpha",
    "Bob Alpha",
    "Ann Alpha",
  ]);
  expect(subRows.map((btn) => btn.querySelector(".sub-snippet")?.textContent?.trim())).toEqual([
    "Alpha third snippet",
    "Alpha second snippet",
    "Alpha first snippet",
  ]);

  // DEC-022: container width/height and other rows' heights never jump.
  expect(rect(listBox)).toEqual(listBefore);
  expect(rect(items[2]!).height).toBe(soloBefore.height);

  // Expanding Beta collapses Alpha (only one conversation expanded at a time).
  toggles[1]!.click();
  await tick();
  expect(toggles[0]!.getAttribute("aria-expanded")).toBe("false");
  expect(items[0]!.querySelectorAll("button.sub-row")).toHaveLength(0);
  expect(toggles[1]!.getAttribute("aria-expanded")).toBe("true");
  expect(items[1]!.querySelectorAll("button.sub-row")).toHaveLength(2);

  // Clicking Beta's toggle again collapses it.
  toggles[1]!.click();
  await tick();
  expect(toggles[1]!.getAttribute("aria-expanded")).toBe("false");
  expect(items[1]!.querySelectorAll("button.sub-row")).toHaveLength(0);
});

test("keyboard: ArrowRight expands and ArrowLeft collapses the focused conversation", async () => {
  const onopen = vi.fn();
  render(MessageList, { store: storeWithThreads(), onopen });
  await expect.element(page.getByText("Alpha thread")).toBeVisible();

  const alphaRow = document.querySelector<HTMLButtonElement>("button.row")!;
  alphaRow.focus();
  await userEvent.keyboard("{ArrowRight}");
  await tick();

  const subRows = [...document.querySelectorAll<HTMLButtonElement>("button.sub-row")];
  expect(subRows).toHaveLength(3);

  // ArrowLeft while focused on a sub-row collapses and returns focus to the conversation row.
  subRows[1]!.focus();
  await userEvent.keyboard("{ArrowLeft}");
  await tick();
  expect(document.querySelectorAll("button.sub-row")).toHaveLength(0);
  expect(document.activeElement).toBe(alphaRow);
});

test("clicking a sub-row selects the conversation and opens/scrolls the reading pane to that message's card", async () => {
  await page.viewport(1400, 700);
  const allMsgs = [...threadAMsgs, soloMsg];
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.messages.mockResolvedValue(pageOf(allMsgs));
  native.setFlags.mockResolvedValue(ok(null));
  native.message.mockImplementation(async (_a: string, _f: string, uid: number) => {
    const header = allMsgs.find((candidate) => candidate.uid === uid)!;
    return ok(body(header, { text: `Body of message ${uid}\n` + "Line\n".repeat(25) }));
  });

  stage = document.createElement("div");
  stage.style.width = "1400px";
  stage.style.height = "700px";
  document.body.appendChild(stage);
  render(MailPage, { target: stage });

  await expect.element(page.getByText("Alpha thread")).toBeVisible();

  // Expand Alpha thread in the middle list.
  const toggle = document.querySelector<HTMLButtonElement>("button.thread-toggle")!;
  toggle.click();
  await tick();

  // Click the oldest message (Ann Alpha, uid 1) in the sub-rows.
  const subRows = [...document.querySelectorAll<HTMLButtonElement>("button.sub-row")];
  expect(subRows).toHaveLength(3);
  subRows[2]!.click();

  await expect.element(page.getByText("Body of message 1")).toBeVisible();
  const openCard = document.querySelector<HTMLElement>("[data-open-card]");
  expect(openCard?.dataset.messageKey).toBe(`${account.id}/INBOX/1`);
  expect(subRows[2]!.getAttribute("aria-current")).toBe("true");
});
