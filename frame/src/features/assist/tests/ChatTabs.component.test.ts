import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type { PageAssistChatsV1, PageAssistStatusV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { PROFILE } from "$shared/testing/work-models";
import { emitNativeEvent } from "$shared/testing/native-events";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import {
  CONVERSATION,
  SPACE,
  TAB,
  chatTab,
  chats,
  person,
  reply,
  resetSeq,
  status,
  text,
} from "./fixtures";

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  select: vi.fn(async () => true),
  close: vi.fn(async () => true),
  newChat: vi.fn(async () => true),
  ask: vi.fn(async () => ({ reply: 2, fault: null })),
  statusCalls: 0,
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
    pageAssistTabSelect: native.select,
    pageAssistTabClose: native.close,
    pageAssistNew: native.newChat,
    pageAssistAsk: native.ask,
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

const settle = () => new Promise((done) => requestAnimationFrame(() => done(null)));
const tabOf = (id: string) => document.querySelector<HTMLElement>(`[role="tab"][data-tab="${id}"]`);
const tabIds = () =>
  [...document.querySelectorAll<HTMLElement>('[role="tab"]')].map((el) => el.dataset.tab);
const titles = () =>
  [...document.querySelectorAll<HTMLElement>('[role="tab"] .title')].map((el) => el.textContent);
/** The strip's New button: the only one of the strip. */
const newButton = () => document.querySelector<HTMLButtonElement>("[data-assist] .strip .new");
const closeButtons = () => [
  ...document.querySelectorAll<HTMLElement>('[data-assist] .chat button[aria-label="Close chat"]'),
];
const rect = (element: Element | null) => {
  const { x, y, width, height } = element!.getBoundingClientRect();
  return { x, y, width, height };
};

beforeEach(() => {
  vi.clearAllMocks();
  native.statusCalls = 0;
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

/** Mounts the panel on a chat with the given strip; waits until Rust's snapshot shows. */
async function open(
  snapshot: PageAssistChatsV1,
  next: PageAssistStatusV1 = status(TALK),
  { width = 400 }: { width?: number } = {},
) {
  native.status = next;
  native.chats = snapshot;
  await page.viewport(width, 820);
  const screen = await render(PanelStage, { profile: PROFILE, onclose: vi.fn() });
  // The field's name is localized, so it is found by role alone.
  const field = screen.getByRole("textbox");
  await expect.element(field).toBeVisible();
  await vi.waitFor(() => expect(tabIds()).toEqual(snapshot.tabs.map((item) => item.id)));
  return screen;
}

/** Changes what Rust holds and tells the panel to read it again, as Rust does. */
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
  await vi.waitFor(() => expect(tabIds()).toEqual(snapshot.tabs.map((item) => item.id)));
  await settle();
}

const THREE = chats({
  tabs: [
    chatTab("c1", "Worth reading"),
    chatTab("c2", "", { running: true }),
    chatTab("c3", "Draft reply", { waiting: true }),
  ],
  active: "c1",
});

test("the tabs render in order, the shown one is selected, and the marks are named", async () => {
  await open(THREE);
  expect(titles()).toEqual(["Worth reading", "New chat", "Draft reply"]);
  expect(tabOf("c1")?.getAttribute("aria-selected")).toBe("true");
  expect(tabOf("c2")?.getAttribute("aria-selected")).toBe("false");
  await expect.element(page.getByRole("tab", { name: /Answering/ })).toBeInTheDocument();
  await expect.element(page.getByRole("tab", { name: /Waiting for you/ })).toBeInTheDocument();
  await expect.element(page.getByRole("tablist", { name: "Chats" })).toBeInTheDocument();
  expect(document.querySelectorAll('[role="tablist"] button[aria-label="Close chat"]').length).toBe(
    0,
  );
  const owned =
    document.querySelector('[role="tablist"]')?.getAttribute("aria-owns")?.split(" ") ?? [];
  expect(owned).toEqual(["assist-tab-c1", "assist-tab-c2", "assist-tab-c3"]);
});

test("a click selects a tab; its close button closes it and selects nothing", async () => {
  await open(THREE);
  await userEvent.click(tabOf("c3")!);
  expect(native.select).toHaveBeenCalledExactlyOnceWith(SPACE, "c3");
  expect(closeButtons()).toHaveLength(3);
  await userEvent.click(closeButtons()[0]!);
  expect(native.close).toHaveBeenCalledExactlyOnceWith(SPACE, "c1");
  expect(native.select).toHaveBeenCalledTimes(1);
});

test("New is off for an empty chat and at 24 tabs, and says why at the limit", async () => {
  await open(THREE, status([]));
  expect(newButton()?.disabled).toBe(true);
  await change(THREE, status(TALK));
  await vi.waitFor(() => expect(newButton()?.disabled).toBe(false));
  await userEvent.click(newButton()!);
  expect(native.newChat).toHaveBeenCalledExactlyOnceWith(SPACE);

  const full = chats({
    tabs: Array.from({ length: 24 }, (_, index) => chatTab(`c${index + 1}`, `Chat ${index + 1}`)),
    active: "c1",
  });
  await change(full);
  expect(newButton()?.disabled).toBe(true);
  expect(newButton()?.getAttribute("aria-label")).toBe("Close a chat to open another.");
});

test("adding, removing and switching chats change only the strip", async () => {
  await open(THREE, status(TALK));
  const measure = () => ({
    header: rect(document.querySelector(".shared-tool-header")),
    thread: rect(document.querySelector("[data-assist-thread]")),
    composer: rect(document.querySelector(".composer")),
    strip: rect(document.querySelector("[data-assist] .strip")),
  });
  const before = measure();
  expect(before.strip.height).toBe(36);

  const same = (after: ReturnType<typeof measure>) => {
    expect(after.header).toEqual(before.header);
    expect(after.thread).toEqual(before.thread);
    expect(after.composer).toEqual(before.composer);
    expect(after.strip.height).toBe(36);
  };

  // Adding a fourth chat: the strip gains a tab, nothing else moves.
  await change(chats({ tabs: [...THREE.tabs, chatTab("c4", "Fourth")], active: "c1" }));
  same(measure());
  expect(tabIds()).toHaveLength(4);

  // Removing one and switching the shown chat in the same change.
  await change(
    chats({ tabs: THREE.tabs.slice(1), active: "c2" }),
    status(TALK, { conversation: { id: "c2", title: null, messages: TALK, seq: 40 } }),
  );
  same(measure());
  expect(tabOf("c2")?.getAttribute("aria-selected")).toBe("true");

  // Switching alone, by a click on a tab: the strip changes its selection only.
  await userEvent.click(tabOf("c3")!);
  same(measure());
});

test("long German and Russian labels stay inside their box and the strip keeps its size", async () => {
  const long = (locale: string) =>
    chats({
      tabs: [
        chatTab(
          "c1",
          locale === "de"
            ? "Ein sehr langer Chat über die Preise im Pro-Tarif und alle Zusätze"
            : "Очень длинный чат о ценах на тариф Pro и все дополнительные опции",
        ),
        chatTab("c2", "Kurz"),
      ],
      active: "c1",
    });
  const labels: Record<string, string> = { de: "Neuer Chat", ru: "Новый чат" };
  for (const locale of ["de", "ru"]) {
    await applyLanguage(locale);
    const screen = await open(long(locale));
    expect(rect(document.querySelector("[data-assist] .strip")).height).toBe(36);
    const list = rect(document.querySelector('[data-assist] [role="tablist"]'));
    for (const element of document.querySelectorAll<HTMLElement>('[role="tab"] .title')) {
      const chat = element.closest<HTMLElement>(".chat")!;
      expect(rect(chat).width).toBeLessThanOrEqual(180);
      const truncated = element.scrollWidth > element.clientWidth;
      if (truncated) expect(getComputedStyle(element).textOverflow).toBe("ellipsis");
      expect(rect(element).width).toBeLessThanOrEqual(rect(chat).width);
      expect(rect(element).height).toBeLessThanOrEqual(list.height);
    }
    expect(newButton()?.getAttribute("aria-label")).toBe(labels[locale]);
    await screen.unmount();
  }
});

test("the strip reads the same in light and dark themes", async () => {
  for (const theme of ["dark", "light"]) {
    document.documentElement.dataset.theme = theme;
    const screen = await open(THREE);
    const shown = tabOf("c1")!.closest<HTMLElement>(".chat")!;
    expect(getComputedStyle(shown).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
    expect(rect(document.querySelector("[data-assist] .strip")).height).toBe(36);
    await screen.unmount();
  }
});

/** Eight chats, more than the strip shows at the panel's width. */
const MANY = Array.from({ length: 8 }, (_, index) =>
  chatTab(`m${index + 1}`, `A chat about topic ${index + 1}`),
);
const stripList = () => document.querySelector<HTMLElement>("[data-assist] .strip .list")!;
/** The shown chat (tab and close button) lies wholly inside the strip's visible part. */
const inView = (id: string) => {
  const box = stripList().getBoundingClientRect();
  const at = tabOf(id)!.closest<HTMLElement>(".chat")!.getBoundingClientRect();
  return at.left >= box.left - 1 && at.right <= box.right + 1;
};

test("a new chat's tab is scrolled into view when it joins the strip (T-783)", async () => {
  await open(chats({ tabs: MANY, active: "m1" }));
  expect(stripList().scrollWidth).toBeGreaterThan(stripList().clientWidth);
  expect(inView("m1")).toBe(true);
  expect(inView("m8")).toBe(false);

  // New chat: Rust shows the new chat first, and lists it as a tab once it is saved.
  await change(chats({ tabs: MANY, active: "fresh" }));
  await change(chats({ tabs: [...MANY, chatTab("fresh", "Fresh question")], active: "fresh" }));
  expect(tabOf("fresh")?.getAttribute("aria-selected")).toBe("true");
  await vi.waitFor(() => expect(inView("fresh")).toBe(true));

  // Both at once: a chat listed and shown in the same snapshot.
  await change(
    chats({
      tabs: [chatTab("other", "Another chat"), ...MANY, chatTab("fresh", "Fresh question")],
      active: "other",
    }),
  );
  await vi.waitFor(() => expect(inView("other")).toBe(true));
});

test("switching to a chat out of view scrolls it in, at once under reduced motion", async () => {
  await open(chats({ tabs: MANY, active: "m1" }));
  const scrolls = vi.spyOn(stripList(), "scrollTo");

  await change(chats({ tabs: MANY, active: "m8" }));
  await vi.waitFor(() => expect(inView("m8")).toBe(true));
  expect(scrolls).toHaveBeenLastCalledWith(expect.objectContaining({ behavior: "smooth" }));
  expect(tabOf("m8")?.getAttribute("aria-selected")).toBe("true");

  document.documentElement.dataset.reduceMotion = "true";
  try {
    await change(chats({ tabs: MANY, active: "m1" }));
    await vi.waitFor(() =>
      expect(scrolls).toHaveBeenLastCalledWith(expect.objectContaining({ behavior: "auto" })),
    );
    // No animation: it is in view on the next frame.
    await settle();
    expect(inView("m1")).toBe(true);
  } finally {
    delete document.documentElement.dataset.reduceMotion;
  }
});

test("only the keyboard moves between tabs, selects, closes and keeps focus visible", async () => {
  await open(THREE);
  // A key press first: from here on Chromium shows the focus ring for focus moved in code.
  await userEvent.keyboard("{Shift}");
  tabOf("c1")!.focus();
  expect(tabOf("c1")!.matches(":focus-visible")).toBe(true);
  await userEvent.keyboard("{ArrowRight}");
  expect(document.activeElement).toBe(tabOf("c2"));
  await userEvent.keyboard("{End}");
  expect(document.activeElement).toBe(tabOf("c3"));
  await userEvent.keyboard("{Home}");
  expect(document.activeElement).toBe(tabOf("c1"));
  await userEvent.keyboard("{ArrowLeft}");
  expect(document.activeElement).toBe(tabOf("c3"));
  await userEvent.keyboard("{Enter}");
  expect(native.select).toHaveBeenCalledExactlyOnceWith(SPACE, "c3");
  tabOf("c2")!.focus();
  await userEvent.keyboard("{Delete}");
  expect(native.close).toHaveBeenCalledExactlyOnceWith(SPACE, "c2");
  expect(document.activeElement).toBe(tabOf("c3"));
});
