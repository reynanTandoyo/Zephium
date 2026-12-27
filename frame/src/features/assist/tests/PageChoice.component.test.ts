import { beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type { PageAssistStatusV1 } from "$shared/ipc/bindings";
import { PROFILE } from "$shared/testing/work-models";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { SPACE, TAB, person, reply, status, text } from "./fixtures";

const OTHER = "tab-2";
const OTHER_CHAT = "c2";
const GITHUB = { tab: OTHER, host: "github.com", title: "Zephium · GitHub" };

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  statusCalls: 0,
  ask: vi.fn(async () => ({ reply: 2, fault: null })),
  stop: vi.fn(async () => true),
  focus: vi.fn(async () => true),
  decide: vi.fn(async () => true),
  continueWork: vi.fn(async () => ({ work: "w1", fault: null })),
  pick: vi.fn(async () => ({ pick: null, fault: null })),
  pickCancel: vi.fn(async () => true),
  detach: vi.fn(async () => true),
  close: vi.fn(async () => true),
  fresh: vi.fn(async () => true),
  history: vi.fn(async () => ({
    version: 2,
    conversations: [
      { id: "c1", title: "Worth reading", space: "space-1", updated_ms: Date.now() - 3_600_000 },
    ],
  })),
  open: vi.fn(async () => true),
  url: vi.fn(async () => ({ accepted: true, operation_id: null })),
  surface: vi.fn(async () => true),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({ surface: { open: native.surface } }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { models } = await import("$shared/testing/work-models");
  return mockBindings({
    pageAssistStatus: async () => {
      native.statusCalls++;
      return native.status!;
    },
    pageAssistAsk: native.ask,
    pageAssistStop: native.stop,
    pageAssistFocus: native.focus,
    pageAssistDecide: native.decide,
    pageAssistContinue: native.continueWork,
    pageAssistPick: native.pick,
    pageAssistPickCancel: native.pickCancel,
    pageAssistDetach: native.detach,
    pageAssistClose: native.close,
    pageAssistNew: native.fresh,
    pageAssistHistory: native.history,
    pageAssistOpen: native.open,
    browserOpenUrl: native.url,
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
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
});

async function open(next: PageAssistStatusV1) {
  native.status = next;
  await page.viewport(400, 820);
  const onclose = vi.fn();
  const screen = await render(PanelStage, { profile: PROFILE, onclose });
  const field = screen.getByRole("textbox", { name: "Ask Zephium…" });
  await expect.element(field).toBeVisible();
  await expect.poll(() => native.statusCalls).toBeGreaterThan(0);
  return { screen, field };
}

test("a page taken off the chat stays off through three messages and a tab change; + puts it back", async () => {
  const { screen, field } = await open(status());
  const say = async (words: string, attachments: unknown[]) => {
    const sent = native.ask.mock.calls.length + 1;
    await field.fill(words);
    await userEvent.keyboard("{Enter}");
    await expect.poll(() => native.ask.mock.calls.length).toBe(sent);
    await expect.element(field).toHaveValue("");
    expect(native.ask).toHaveBeenLastCalledWith(
      expect.objectContaining({ text: words, attachments }),
    );
  };

  await screen.getByRole("button", { name: "Remove news.ycombinator.com" }).click();
  await expect
    .element(screen.getByRole("button", { name: "Remove news.ycombinator.com" }))
    .not.toBeInTheDocument();
  await say("One", []);

  // The person changes tab between messages: the other tab's page does not go along.
  native.status = status([person(1, "One", []), reply(2, [text("Noted.")])], {
    tab: OTHER,
    page: GITHUB,
  });
  const reads = native.statusCalls;
  setTabs({
    tabs: [
      tab(TAB, "https://news.ycombinator.com/", "Hacker News"),
      tab(OTHER, "https://github.com/zephium", "Zephium · GitHub"),
    ],
    active: OTHER,
  });
  await expect.poll(() => native.statusCalls).toBeGreaterThan(reads);
  await new Promise(requestAnimationFrame);
  await say("Two", []);
  await say("Three", []);
  await expect
    .element(screen.getByRole("button", { name: "Remove github.com" }))
    .not.toBeInTheDocument();

  // + puts the page back, and the next message carries it.
  await screen.getByRole("button", { name: "Add" }).click();
  await page.getByRole("menuitem", { name: "Attach this page" }).click();
  await expect.element(screen.getByRole("button", { name: "Remove github.com" })).toBeVisible();
  await say("Four", [{ kind: "page", tab: OTHER }]);
});

test("a new chat starts with the page; the first chat keeps its choice when it is opened again", async () => {
  const { screen, field } = await open(status([person(1, "Hi"), reply(2, [text("Noted.")])]));
  const say = async (words: string, attachments: unknown[]) => {
    const sent = native.ask.mock.calls.length + 1;
    await field.fill(words);
    await userEvent.keyboard("{Enter}");
    await expect.poll(() => native.ask.mock.calls.length).toBe(sent);
    await expect.element(field).toHaveValue("");
    expect(native.ask).toHaveBeenLastCalledWith(
      expect.objectContaining({ text: words, attachments }),
    );
  };

  await screen.getByRole("button", { name: "Remove news.ycombinator.com" }).click();
  await expect
    .element(screen.getByRole("button", { name: "Remove news.ycombinator.com" }))
    .not.toBeInTheDocument();

  // A new chat from History starts with the page in front.
  native.status = status([], {
    conversation: { id: OTHER_CHAT, title: null, messages: [], seq: 0 },
  });
  await screen.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "History" }).click();
  await screen
    .getByRole("region", { name: "History" })
    .getByRole("button", { name: "New conversation" })
    .click();
  await expect
    .element(screen.getByRole("button", { name: "Remove news.ycombinator.com" }))
    .toBeVisible();
  await say("Hello", [{ kind: "page", tab: TAB }]);

  // Opening the first chat again keeps its choice: the page stays away.
  native.status = status([person(1, "Hi"), reply(2, [text("Noted.")])]);
  await screen.getByRole("button", { name: "More" }).click();
  await page.getByRole("menuitem", { name: "History" }).click();
  await screen.getByRole("button", { name: /^Worth reading/u }).click();
  await expect.element(screen.getByText("Noted.")).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Remove news.ycombinator.com" }))
    .not.toBeInTheDocument();
  await say("Back again", []);
});
