import { beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import type {
  PageAssistChangedV1,
  PageAssistChatsV1,
  PageAssistHistoryV1,
  PageAssistStatusV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { emitNativeEvent } from "$shared/testing/native-events";
import { PROFILE } from "$shared/testing/work-models";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { SPACE, TAB, chats, person, reply, resetSeq, status, text } from "./fixtures";

// T-678 / DEC-034 / DEC-051: a person with saved conversations sees up to five
// of them in the empty panel, reaches the whole list from a header button
// (not only from the More menu), and switches to one with a single click.

const NOW = Date.now();
/** Seven saved conversations, newest first by the clock. */
const PAST: PageAssistHistoryV1 = {
  version: 2,
  conversations: ["A", "B", "C", "D", "E", "F", "G"].map((letter, index) => ({
    id: `c${letter}`,
    title: `Chat ${letter}`,
    space: SPACE,
    updated_ms: NOW - (index + 1) * 600_000,
  })),
};

/** Rust's report that the chat strip changed (a chat was saved, closed or renamed). */
const STRIP: PageAssistChangedV1 = {
  space: SPACE,
  conversation: "c1",
  reply: 0,
  seq: 0,
  kind: { type: "tabs", tabs: [] },
};

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  history: null as PageAssistHistoryV1 | null,
  historyCalls: 0,
  open: vi.fn(async () => true),
  statusCalls: 0,
  // Like Rust, a later read answers with a new list, never the one already shown.
  archive: vi.fn(async (_space: string, id: string, archived: boolean) => {
    const history = native.history;
    if (!history?.conversations.some((past) => past.id === id)) return false;
    native.history = {
      ...history,
      conversations: history.conversations.map((past) =>
        past.id === id ? { ...past, archived } : past,
      ),
    };
    return true;
  }),
  remove: vi.fn(async (_space: string, id: string) => {
    if (native.history)
      native.history = {
        ...native.history,
        conversations: native.history.conversations.filter((past) => past.id !== id),
      };
    return true;
  }),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: { open: vi.fn(async () => true), currentPage: () => null, isModePage: () => false },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { models } = await import("$shared/testing/work-models");
  return mockBindings({
    pageAssistStatus: async () => {
      native.statusCalls++;
      return native.status!;
    },
    pageAssistChats: async () => native.chats!,
    pageAssistHistory: async () => {
      native.historyCalls++;
      return native.history!;
    },
    pageAssistOpen: native.open,
    pageAssistNew: async () => true,
    pageAssistDelete: native.remove,
    pageAssistArchive: native.archive,
    pageAssistClose: async () => true,
    pageAssistStop: async () => true,
    pageAssistFocus: async () => true,
    pageAssistDecide: async () => true,
    pageAssistPickCancel: async () => true,
    pageAssistAsk: async () => ({ reply: 2, fault: null }),
    browserOpenUrl: async () => ({ accepted: true, operation_id: null }),
    workModels: async () => {
      const view = models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" });
      return { ...view, effective: { ...view.effective, page: "claude-code/sonnet" } };
    },
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

beforeEach(() => {
  vi.clearAllMocks();
  native.statusCalls = 0;
  native.historyCalls = 0;
  native.history = PAST;
  native.chats = chats({ tabs: [], active: "" });
  resetSeq();
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
});

async function open(next: PageAssistStatusV1) {
  native.status = next;
  await page.viewport(400, 820);
  const screen = await render(PanelStage, { profile: PROFILE, onclose: vi.fn() });
  await expect.element(screen.getByRole("textbox")).toBeVisible();
  await expect.poll(() => native.statusCalls).toBeGreaterThan(0);
  return screen;
}

const named = (letter: string) => new RegExp(`^Chat ${letter}`, "u");

test("the empty panel lists the five newest conversations and opens one on a click", async () => {
  const screen = await open(status());
  const recent = screen.getByRole("region", { name: "History" });
  await expect.element(recent).toBeVisible();
  for (const letter of ["A", "B", "C", "D", "E"])
    await expect.element(recent.getByRole("button", { name: named(letter) })).toBeVisible();
  for (const letter of ["F", "G"])
    await expect
      .element(recent.getByRole("button", { name: named(letter) }))
      .not.toBeInTheDocument();

  await recent.getByRole("button", { name: named("B") }).click();
  await expect.poll(() => native.open.mock.calls.at(-1)).toEqual([SPACE, "cB"]);
});

test("the empty panel's … reaches the whole list, which holds all seven", async () => {
  const screen = await open(status());
  await screen.getByRole("button", { name: "…", exact: true }).click();
  const sheet = screen.getByRole("region", { name: "History" });
  for (const letter of ["A", "D", "G"])
    await expect.element(sheet.getByRole("button", { name: named(letter) })).toBeVisible();
});

test("a conversation saved while the panel is open is listed without reopening it", async () => {
  native.history = { version: 2, conversations: [] };
  const screen = await open(status());
  await expect.poll(() => native.historyCalls).toBeGreaterThan(0);
  await expect.element(screen.getByRole("button", { name: named("A") })).not.toBeInTheDocument();

  // Rust saved a chat and reported the new strip: the list is read again.
  native.history = PAST;
  const calls = native.historyCalls;
  emitNativeEvent("pageAssistChanged", STRIP);
  await expect.poll(() => native.historyCalls).toBeGreaterThan(calls);
  await expect.element(screen.getByRole("button", { name: named("A") })).toBeVisible();
});

test("a read of the history that fails keeps the list that was already shown", async () => {
  const screen = await open(status());
  await expect.element(screen.getByRole("button", { name: named("A") })).toBeVisible();
  native.history = null;
  const calls = native.historyCalls;
  emitNativeEvent("pageAssistChanged", STRIP);
  await expect.poll(() => native.historyCalls).toBeGreaterThan(calls);
  await expect.element(screen.getByRole("button", { name: named("A") })).toBeVisible();
});

test("a header History button opens the list in a chat that has messages, and a row switches to it", async () => {
  const screen = await open(status([person(1, "Hi"), reply(2, [text("Hello.")])]));
  // No More menu: the button is in the header itself.
  await screen.getByRole("button", { name: "History", exact: true }).click();
  const sheet = screen.getByRole("region", { name: "History" });
  await expect.element(sheet.getByRole("button", { name: named("C") })).toBeVisible();
  await sheet.getByRole("button", { name: named("C") }).click();
  await expect.poll(() => native.open.mock.calls.at(-1)).toEqual([SPACE, "cC"]);
  await expect.element(screen.getByRole("log")).toBeVisible();
});

test("the chat strip is not drawn without chats, and is drawn with them", async () => {
  const empty = await open(status());
  await expect.element(empty.getByRole("tablist")).not.toBeInTheDocument();
  empty.unmount();

  native.chats = chats();
  const withChats = await open(status([person(1, "Hi"), reply(2, [text("Hello.")])]));
  await expect.element(withChats.getByRole("tab", { name: "Worth reading" })).toBeVisible();
});

test("archived chats are not listed in the start view", async () => {
  native.history = structuredClone(PAST);
  native.history.conversations[0]!.archived = true;
  const screen = await open(status());
  const recent = screen.getByRole("region", { name: "History" });
  await expect.element(recent.getByRole("button", { name: named("B") })).toBeVisible();
  await expect.element(recent.getByRole("button", { name: named("A") })).not.toBeInTheDocument();
  // Six chats are not archived: the five newest, and … for the rest.
  await expect.element(recent.getByRole("button", { name: named("F") })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "…", exact: true })).toBeVisible();
});

test("each recent row has Archive and Delete; archive waits for Rust and offers Undo", async () => {
  native.history = structuredClone(PAST);
  const screen = await open(status());
  const recent = screen.getByRole("region", { name: "History" });
  await expect.element(recent.getByRole("button", { name: named("B") })).toBeVisible();
  const items = () => [...document.querySelectorAll<HTMLElement>(".recent-item")];
  const heights = new Set(items().map((item) => Math.round(item.getBoundingClientRect().height)));
  expect(heights.size).toBe(1);
  for (const item of items()) {
    const box = item.getBoundingClientRect();
    for (const button of item.querySelectorAll("button")) {
      const b = button.getBoundingClientRect();
      expect(b.right).toBeLessThanOrEqual(box.right + 0.5);
    }
  }

  await recent.getByRole("button", { name: "Archive “Chat B”" }).click();
  await expect.poll(() => native.archive.mock.calls.at(-1)).toEqual([SPACE, "cB", true]);
  await expect.element(recent.getByRole("button", { name: named("B") })).not.toBeInTheDocument();
  // The next chat moves up into the five.
  await expect.element(recent.getByRole("button", { name: named("F") })).toBeVisible();
  const notice = screen.getByRole("status").filter({ hasText: "Archived “Chat B”" });
  await expect.element(notice).toBeVisible();
  await notice.getByRole("button", { name: m.assist_undo() }).click();
  await expect.poll(() => native.archive.mock.calls.at(-1)).toEqual([SPACE, "cB", false]);
  await expect.element(recent.getByRole("button", { name: named("B") })).toBeVisible();
});

test("delete in the start view takes a second press and Escape backs out", async () => {
  native.history = structuredClone(PAST);
  const screen = await open(status());
  const recent = screen.getByRole("region", { name: "History" });
  const remove = recent.getByRole("button", { name: "Delete “Chat C”" });
  const confirm = recent.getByRole("button", { name: "Click again to delete “Chat C”" });
  await remove.click();
  expect(native.remove).not.toHaveBeenCalled();
  await expect.element(confirm).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect.element(remove).toBeVisible();
  await remove.click();
  await confirm.click();
  await expect.poll(() => native.remove.mock.calls.at(-1)).toEqual([SPACE, "cC"]);
  await expect.element(recent.getByRole("button", { name: named("C") })).not.toBeInTheDocument();
});

test("a recent row's age is compact and carries its exact time", async () => {
  const now = Date.now();
  const ages = [20_000, 15 * 60_000, 8 * 3_600_000, 2 * 86_400_000, 3 * 7 * 86_400_000];
  native.history = {
    version: 2,
    conversations: ages.map((age, index) => ({
      id: `age${index}`,
      title: `Aged ${index}`,
      space: SPACE,
      updated_ms: now - age - 5_000,
    })),
  };
  await open(status());
  await expect
    .poll(() =>
      [...document.querySelectorAll(".recent-item time")].map((time) => time.textContent?.trim()),
    )
    .toEqual(["now", "15m", "8h", "2d", "3w"]);
  const time = document.querySelector<HTMLTimeElement>(".recent-item time")!;
  expect(new Date(time.dateTime).getTime()).toBe(now - 20_000 - 5_000);
});
