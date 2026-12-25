import { beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type {
  PageAssistChatsV1,
  PageAssistHistoryV1,
  PageAssistMessageV1,
  PageAssistStatusV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import * as toolHost from "$session/tools.svelte";
import FullPageStage from "./FullPageStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { SPACE, TAB, chats, person, reply, resetSeq, status, text } from "./fixtures";

// T-793 (DEC-088): Ask Zephium has a Full mode like the other tools. The side
// panel's Full mode button opens it as a page of its own and the page's Side
// panel button turns it back; both show the one session, so the chat, the
// draft, the place in the thread and a running answer carry over unchanged.

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  history: null as PageAssistHistoryV1 | null,
  statusCalls: 0,
  close: vi.fn(async () => true),
  stop: vi.fn(async () => true),
  surfaceOpen: vi.fn(async () => true),
  surfaceClose: vi.fn(async () => true),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: {
    open: native.surfaceOpen,
    close: native.surfaceClose,
    currentPage: () => "ask",
    isModePage: () => false,
  },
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
    pageAssistHistory: async () => native.history!,
    pageAssistOpen: async () => true,
    pageAssistNew: async () => true,
    pageAssistDelete: async () => true,
    pageAssistArchive: async () => true,
    pageAssistClose: native.close,
    pageAssistStop: native.stop,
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

/** Every test has its own profile, so no shared session outlives its test into the next. */
let serial = 0;
let profile = "";

beforeEach(() => {
  vi.clearAllMocks();
  // A dock asked for in an earlier test never landed here (no native return): drop it.
  toolHost.close();
  native.statusCalls = 0;
  native.chats = chats();
  native.history = {
    version: 2,
    conversations: [
      { id: "c1", title: "Worth reading", space: SPACE, updated_ms: Date.now() - 60_000 },
      { id: "c9", title: "Trip to Lisbon", space: SPACE, updated_ms: Date.now() - 7_200_000 },
    ],
  };
  resetSeq();
  profile = `profile-${++serial}`;
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
    profile,
  });
});

/** A long chat, so the thread scrolls in either host. */
const LONG: PageAssistMessageV1[] = Array.from({ length: 16 }, (_, index) => [
  person(index * 2 + 1, `Question ${index + 1}`),
  reply(index * 2 + 2, [
    text(`Answer ${index + 1}. ${"A sentence that takes a line or two to read. ".repeat(6)}`),
  ]),
]).flat();

async function show(
  where: "panel" | "page",
  next: PageAssistStatusV1,
  size = { width: 1100, height: 760 },
) {
  native.status = next;
  await page.viewport(size.width + 40, size.height + 40);
  const screen = await render(FullPageStage, { where, profile, ...size });
  await expect.element(screen.getByRole("textbox", { name: "Ask Zephium…" })).toBeVisible();
  await expect.poll(() => native.statusCalls).toBeGreaterThan(0);
  return screen;
}

const thread = () => document.querySelector<HTMLElement>("[data-assist-thread]")!;

/** The message at the top of the thread and how far below its top it stands. */
function topMessage() {
  const scroller = thread();
  const top = scroller.getBoundingClientRect().top;
  const list = scroller.querySelector('[role="log"]')!;
  for (const child of list.children) {
    const box = child.getBoundingClientRect();
    if (box.bottom > top) return { text: child.textContent ?? "", offset: box.top - top };
  }
  return null;
}

test("the side panel has a Full mode button that opens Ask in full and keeps the chat running", async () => {
  const working = status([person(1, "Summarize"), reply(2, [], { state: "working", cost: null })]);
  const screen = await show("panel", working);
  const field = screen.getByRole("textbox", { name: "Ask Zephium…" });
  await field.fill("And the comments?");
  await expect.element(screen.getByRole("button", { name: "Stop" })).toBeVisible();

  await screen.getByRole("button", { name: m.tool_open_full() }).click();
  expect(native.surfaceOpen).toHaveBeenCalledWith("ask");
  // Native confirms the page: the panel gives way to it.
  await screen.rerender({ where: "page" });

  const fullPage = screen.getByRole("region", { name: m.panel_ask_zephium() });
  await expect.element(fullPage).toBeVisible();
  expect(document.querySelector("[data-assist-page]")).not.toBeNull();
  // The same chat: its draft, and its answer still being written, with nothing closed or stopped.
  await expect
    .element(screen.getByRole("textbox", { name: "Ask Zephium…" }))
    .toHaveValue("And the comments?");
  await expect.element(screen.getByRole("button", { name: "Stop" })).toBeVisible();
  await expect.element(screen.getByText("Summarize")).toBeVisible();
  expect(native.close).not.toHaveBeenCalled();
  expect(native.stop).not.toHaveBeenCalled();
  // The page has no Full mode of its own; it goes back by its Side panel button.
  expect(document.querySelector(`[aria-label="${m.tool_open_full()}"]`)).toBeNull();
  await expect.element(screen.getByRole("button", { name: m.tool_dock_panel() })).toBeVisible();
});

test("the page's Side panel button turns it back into the panel with the same chat", async () => {
  const working = status([person(1, "Summarize"), reply(2, [], { state: "working", cost: null })]);
  const screen = await show("page", working);
  await screen.getByRole("textbox", { name: "Ask Zephium…" }).fill("One more thing");

  await screen.getByRole("button", { name: m.tool_dock_panel() }).click();
  expect(native.surfaceClose).toHaveBeenCalledOnce();
  // The page closes once native has gone back; the panel opens in its place.
  await screen.rerender({ where: "panel" });

  await expect
    .element(screen.getByRole("textbox", { name: "Ask Zephium…" }))
    .toHaveValue("One more thing");
  await expect.element(screen.getByRole("button", { name: "Stop" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: m.tool_open_full() })).toBeVisible();
  expect(native.close).not.toHaveBeenCalled();
  expect(native.stop).not.toHaveBeenCalled();
});

test("leaving the page by Back closes the chat as closing the panel does", async () => {
  const screen = await show("page", status([person(1, "Summarize"), reply(2, [text("Done.")])]));
  await screen.getByRole("button", { name: m.settings_back() }).click();
  expect(native.surfaceClose).toHaveBeenCalledOnce();
  expect(native.close).not.toHaveBeenCalled();
  await screen.rerender({ where: "none" });
  await expect.poll(() => native.close.mock.calls).toEqual([[SPACE]]);
});

test("Escape on the page steps back from a sheet but never leaves the page", async () => {
  const screen = await show("page", status([person(1, "Summarize"), reply(2, [text("Done.")])]), {
    width: 760,
    height: 700,
  });
  await screen.getByRole("textbox", { name: "Ask Zephium…" }).click();
  await userEvent.keyboard("{Escape}");
  await screen.getByRole("button", { name: m.assist_history(), exact: true }).click();
  await expect
    .element(screen.getByRole("searchbox", { name: m.assist_history_search() }))
    .toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect
    .element(screen.getByRole("searchbox", { name: m.assist_history_search() }))
    .not.toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  expect(native.surfaceClose).not.toHaveBeenCalled();
  expect(document.querySelector("[data-assist-page]")).not.toBeNull();
});

test("a wide page keeps History as a column beside the chat; a narrow one keeps its button", async () => {
  const wide = await show("page", status([person(1, "Summarize"), reply(2, [text("Done.")])]), {
    width: 1200,
    height: 760,
  });
  const side = () => document.querySelector<HTMLElement>("[data-assist-side]");
  await expect.poll(side).not.toBeNull();
  await expect.element(wide.getByText("Trip to Lisbon")).toBeVisible();
  expect(side()!.querySelector("[data-docked] h2")?.textContent).toBe(m.assist_history());
  // History is already open, so the header and the More menu do not offer it again.
  expect(
    document.querySelector(`.internal-toolbar [aria-label="${m.assist_history()}"]`),
  ).toBeNull();
  // Opening a chat from the column keeps the column.
  await wide.getByRole("button", { name: /^Trip to Lisbon/u }).click();
  await expect.poll(side).not.toBeNull();
  wide.unmount();

  const narrow = await show("page", status([person(1, "Summarize"), reply(2, [text("Done.")])]), {
    width: 760,
    height: 700,
  });
  await expect
    .element(narrow.getByRole("button", { name: m.assist_history(), exact: true }))
    .toBeVisible();
  expect(side()).toBeNull();
});

test("the start view leaves out History while the column shows it; a narrow page and the panel keep it", async () => {
  const side = () => document.querySelector<HTMLElement>("[data-assist-side]");
  const starts = () => thread().querySelector<HTMLElement>(".recent")?.textContent ?? "";

  const wide = await show("page", status([]), { width: 1200, height: 760 });
  await expect.poll(() => side()?.textContent ?? "").toContain("Trip to Lisbon");
  expect(thread().querySelector(".recent")).toBeNull();
  wide.unmount();

  const narrow = await show("page", status([]), { width: 760, height: 700 });
  await expect.poll(starts).toContain("Trip to Lisbon");
  expect(side()).toBeNull();
  narrow.unmount();

  const panel = await show("panel", status([]), { width: 1100, height: 700 });
  await expect.poll(starts).toContain("Trip to Lisbon");
  panel.unmount();
});

test("the chat uses the width beside History on a wide page", async () => {
  const screen = await show("page", status(LONG), { width: 1600, height: 760 });
  await expect.poll(() => document.querySelector("[data-assist-side]")).not.toBeNull();
  const main = document.querySelector<HTMLElement>("[data-assist-page] .main")!;
  const composer = screen
    .getByRole("textbox", { name: "Ask Zephium…" })
    .element()
    .closest("form, .composer")!;
  const lane = composer.getBoundingClientRect();
  const room = main.getBoundingClientRect();
  expect(lane.width).toBeGreaterThan(room.width - 80);
  expect(lane.width).toBeLessThanOrEqual(1400);
  expect(Math.abs(lane.left + lane.width / 2 - (room.left + room.width / 2))).toBeLessThan(2);
  // The thread spans the column, and the message list fills it too.
  expect(Math.abs(thread().getBoundingClientRect().width - room.width)).toBeLessThan(2);
  const log = thread().querySelector<HTMLElement>('[role="log"]')!.getBoundingClientRect();
  expect(log.width).toBeGreaterThan(room.width - 100);
  screen.unmount();

  // Past the lane's 1400px cap the chat stays centred in the room.
  const wider = await show("page", status(LONG), { width: 2000, height: 760 });
  await expect.poll(() => document.querySelector("[data-assist-side]")).not.toBeNull();
  const roomWide = document
    .querySelector<HTMLElement>("[data-assist-page] .main")!
    .getBoundingClientRect();
  const laneWide = wider
    .getByRole("textbox", { name: "Ask Zephium…" })
    .element()
    .closest("form, .composer")!
    .getBoundingClientRect();
  expect(laneWide.width).toBeGreaterThanOrEqual(1300);
  expect(laneWide.width).toBeLessThanOrEqual(1400);
  expect(
    Math.abs(laneWide.left + laneWide.width / 2 - (roomWide.left + roomWide.width / 2)),
  ).toBeLessThan(2);
});

test("the place in the thread carries over to the page and back", async () => {
  const screen = await show("panel", status(LONG), { width: 1100, height: 700 });
  await expect.element(screen.getByText("Question 16")).toBeInTheDocument();
  const scroller = thread();
  await expect.poll(() => scroller.scrollHeight > scroller.clientHeight * 3).toBe(true);
  scroller.scrollTop = Math.round(scroller.scrollHeight * 0.4);
  scroller.dispatchEvent(new Event("scroll"));
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const before = topMessage()!;
  expect(before.text).toMatch(/Question|Answer/u);

  await screen.getByRole("button", { name: m.tool_open_full() }).click();
  await screen.rerender({ where: "page" });
  await expect.poll(() => document.querySelector("[data-assist-page]")).not.toBeNull();
  await expect.poll(() => topMessage()?.text).toBe(before.text);
  const after = topMessage()!;
  expect(Math.abs(after.offset - before.offset)).toBeLessThan(4);
  // Not at the end: the reader's place, not the newest message.
  const shown = thread();
  expect(shown.scrollHeight - shown.scrollTop - shown.clientHeight).toBeGreaterThan(100);

  await screen.getByRole("button", { name: m.tool_dock_panel() }).click();
  await screen.rerender({ where: "panel" });
  await expect.poll(() => topMessage()?.text).toBe(before.text);
  expect(native.close).not.toHaveBeenCalled();
});

test("a chat at its end stays at its end, following what arrives, after the switch", async () => {
  const screen = await show("panel", status(LONG), { width: 1100, height: 700 });
  const scroller = thread();
  await expect
    .poll(() => scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight)
    .toBeLessThan(32);
  await screen.getByRole("button", { name: m.tool_open_full() }).click();
  await screen.rerender({ where: "page" });
  await expect.poll(() => document.querySelector("[data-assist-page]")).not.toBeNull();
  await expect
    .poll(() => {
      const shown = thread();
      return shown.scrollHeight - shown.scrollTop - shown.clientHeight;
    })
    .toBeLessThan(32);
  await expect.element(screen.getByText("Question 16")).toBeVisible();
});
