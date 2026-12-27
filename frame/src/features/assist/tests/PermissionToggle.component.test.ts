import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type {
  PageAssistChatsV1,
  PageAssistPermissionV1,
  PageAssistStatusV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { PROFILE } from "$shared/testing/work-models";
import { emitNativeEvent } from "$shared/testing/native-events";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { CONVERSATION, SPACE, TAB, chats, person, reply, resetSeq, status, text } from "./fixtures";

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  permission: vi.fn(async (): Promise<boolean> => true),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: { open: vi.fn(async () => true), currentPage: () => null, isModePage: () => false },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { models } = await import("$shared/testing/work-models");
  return mockBindings({
    pageAssistStatus: async () => native.status!,
    pageAssistChats: async () => native.chats!,
    pageAssistPermission: native.permission,
    pageAssistClose: async () => true,
    pageAssistStop: async () => true,
    pageAssistFocus: async () => true,
    pageAssistDecide: async () => true,
    pageAssistPickCancel: async () => true,
    pageAssistHistory: async () => ({ version: 2, conversations: [] }),
    browserOpenUrl: async () => ({ accepted: true, operation_id: null }),
    workModels: async () => {
      const view = models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" });
      return { ...view, effective: { ...view.effective, page: "claude-code/sonnet" } };
    },
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

const TALK = [person(1, "What is worth reading?"), reply(2, [text("Three things, mostly.")])];
const WORKING = [person(1, "Still thinking"), reply(2, [], { state: "working" })];

const settle = () => new Promise((done) => requestAnimationFrame(() => done(null)));
const rect = (element: Element | null) => {
  const { x, y, width, height } = element!.getBoundingClientRect();
  return { x, y, width, height };
};
const trigger = () => document.querySelector<HTMLElement>("[data-assist] .bar .permission");
const bar = () => document.querySelector<HTMLElement>("[data-assist] .bar");
/** The mode the trigger says: a lock in the bar, its words in its name and tooltip. */
const shown = () => trigger()?.getAttribute("aria-label") ?? "";
/** The lock drawn for the mode: closed asks first, open allows. */
const lock = () =>
  document.querySelector<HTMLElement>("[data-assist] .bar .toggle")?.dataset.mode ?? "";

beforeEach(() => {
  vi.clearAllMocks();
  resetSeq();
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
});

afterEach(async () => {
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
});

/** The mode's words, in the current interface language. */
const wordOf = (permission: PageAssistPermissionV1) =>
  permission === "always_allow" ? m.ask2_permission_allow() : m.ask2_permission_ask();

/** Mounts the panel on a chat; waits until the trigger shows Rust's mode. */
async function open(
  snapshot: PageAssistChatsV1,
  next: PageAssistStatusV1 = status(TALK),
  width = 400,
) {
  native.status = next;
  native.chats = snapshot;
  await page.viewport(width, 820);
  const screen = await render(PanelStage, { profile: PROFILE, onclose: vi.fn() });
  await expect.element(screen.getByRole("textbox")).toBeVisible();
  await vi.waitFor(() => expect(shown()).toContain(wordOf(snapshot.permission)));
  return screen;
}

/** Tells the panel that Rust's answer changed, and waits for the mode it now shows. */
async function change(snapshot: PageAssistChatsV1, next?: PageAssistStatusV1) {
  native.chats = snapshot;
  if (next) native.status = next;
  emitNativeEvent("pageAssistChanged", {
    space: SPACE,
    conversation: CONVERSATION,
    reply: 0,
    seq: 0,
    kind: { type: "invalidated" },
  });
  await vi.waitFor(() => expect(shown()).toContain(wordOf(snapshot.permission)));
  await settle();
}

const ASK = chats({ permission: "always_ask" });
const ALLOW = chats({ permission: "always_allow" });

test("the trigger shows the chat's mode as a lock and names it in words", async () => {
  await open(ASK);
  expect(lock()).toBe("always_ask");
  await vi.waitFor(() => expect(trigger()?.title).toBe("Permissions: Always ask"));
  // No visible word: the lock alone sits in the bar.
  expect(trigger()?.innerText.trim()).toBe("");
  await expect
    .element(page.getByRole("button", { name: "Permissions: Always ask" }))
    .toBeInTheDocument();
});

test("choosing the other mode asks Rust once; the mode shown follows Rust's answer", async () => {
  await open(ASK);
  native.chats = ALLOW;
  await userEvent.click(trigger()!);
  const allowItem = page.getByRole("menuitemradio", { name: /Always allow/u });
  await expect.element(allowItem).toBeInTheDocument();
  await userEvent.click(allowItem.element());
  await vi.waitFor(() => expect(native.permission).toHaveBeenCalledTimes(1));
  expect(native.permission).toHaveBeenCalledExactlyOnceWith(SPACE, CONVERSATION, "always_allow");
  await vi.waitFor(() => expect(shown()).toBe("Permissions: Always allow"));
  expect(lock()).toBe("always_allow");
});

test("choosing the mode the chat already has asks nothing", async () => {
  await open(ASK);
  await userEvent.click(trigger()!);
  await userEvent.click(page.getByRole("menuitemradio", { name: /Always ask/u }).element());
  await settle();
  expect(native.permission).not.toHaveBeenCalled();
});

test("a refused change leaves the old mode shown: the frame holds no decision of its own", async () => {
  await open(ASK);
  native.permission.mockResolvedValueOnce(false);
  await userEvent.click(trigger()!);
  const allowItem = page.getByRole("menuitemradio", { name: /Always allow/u });
  await expect.element(allowItem).toBeInTheDocument();
  await userEvent.click(allowItem.element());
  await vi.waitFor(() => expect(native.permission).toHaveBeenCalledTimes(1));
  await settle();
  expect(shown()).toBe("Permissions: Always ask");
  expect(lock()).toBe("always_ask");
});

test("the notice appears only when Mail was read in the chat", async () => {
  const notice = "Mail was read in this chat, so Zephium asks before every change.";
  await open(ASK);
  expect(document.querySelector('[data-assist] .bar .flag[role="img"]')).toBeNull();
  const before = rect(trigger());
  await change(chats({ permission: "always_ask", context: { ...ASK.context, tainted: true } }));
  await expect.element(page.getByRole("img", { name: notice })).toBeInTheDocument();
  // The notice sits on the lock's corner: the trigger keeps its place and size.
  expect(rect(trigger())).toEqual(before);
  // The lock alone shows, so the tooltip says the mode and the notice.
  await vi.waitFor(() => expect(trigger()?.title).toBe(`Permissions: Always ask. ${notice}`));
  await expect
    .element(page.getByRole("button", { name: `Permissions: Always ask. ${notice}` }))
    .toBeInTheDocument();
});

test("the control is off while the chat is answering", async () => {
  await open(ASK, status(WORKING));
  await vi.waitFor(() =>
    expect(document.querySelector("[data-assist] .toggle")?.hasAttribute("inert")).toBe(true),
  );
  expect(document.querySelector("[data-assist] .toggle")?.hasAttribute("data-busy")).toBe(true);
});

test("switching the mode never resizes the composer bar or its neighbours", async () => {
  await open(ASK);
  const measure = () => ({
    bar: rect(bar()),
    trigger: rect(trigger()),
    field: rect(document.querySelector("textarea")),
  });
  const before = measure();
  await change(ALLOW);
  const after = measure();
  expect(after.bar).toEqual(before.bar);
  expect(after.field).toEqual(before.field);
  expect(after.trigger.width).toBe(before.trigger.width);
  expect(after.trigger.height).toBe(before.trigger.height);
});

test("in German and Russian the mode keeps the same square and the bar stays intact", async () => {
  for (const locale of ["de", "ru"]) {
    await applyLanguage(locale);
    const screen = await open(ASK);
    const width = rect(trigger()).width;
    const barBox = bar()!;
    expect(barBox.scrollWidth).toBeLessThanOrEqual(barBox.clientWidth);
    await change(ALLOW);
    expect(rect(trigger()).width).toBe(width);
    expect(rect(trigger()).x + rect(trigger()).width).toBeLessThanOrEqual(
      rect(barBox).x + rect(barBox).width,
    );
    await screen.unmount();
  }
});

test("the trigger reads the same in light and dark themes", async () => {
  for (const theme of ["dark", "light"]) {
    document.documentElement.dataset.theme = theme;
    const screen = await open(ALLOW);
    expect(getComputedStyle(trigger()!).color).not.toBe("rgba(0, 0, 0, 0)");
    await screen.unmount();
  }
});

test("the keyboard opens, chooses and closes the menu, and focus returns to the trigger", async () => {
  await open(ASK);
  native.chats = ALLOW;
  trigger()!.focus();
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("menu")).toBeInTheDocument();
  // The menu moves focus a moment after a key, so each key waits for the focus
  // the last one gave, as a person reading the menu does; keys sent in one burst
  // would land on the item (or trigger) focus is leaving.
  const item = (name: string) => page.getByRole("menuitemradio", { name });
  await expect.element(item(m.ask2_permission_ask())).toHaveFocus();
  // The menu's focus trap moves focus once more on the frame after it opens; a
  // key sent before that is undone when focus returns to the first row. The
  // second frame covers the move that follows from it.
  await settle();
  await settle();
  await expect.element(item(m.ask2_permission_ask())).toHaveFocus();
  await userEvent.keyboard("{ArrowDown}");
  await expect.element(item(m.ask2_permission_allow())).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(native.permission).toHaveBeenCalledTimes(1));
  expect(native.permission).toHaveBeenCalledExactlyOnceWith(SPACE, CONVERSATION, "always_allow");

  await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
  await userEvent.keyboard("{Enter}");
  await expect.element(page.getByRole("menu")).toBeInTheDocument();
  await expect.poll(() => document.activeElement?.closest("[role='menu']") ?? null).not.toBeNull();
  await userEvent.keyboard("{Escape}");
  await expect.element(page.getByRole("menu")).not.toBeInTheDocument();
  expect(document.activeElement).toBe(trigger());
});
