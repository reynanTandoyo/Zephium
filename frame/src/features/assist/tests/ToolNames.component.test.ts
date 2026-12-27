import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PageAssistBlockV1, PageAssistToolV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import Reply from "../components/Reply.svelte";
import ToolBlock from "../components/blocks/ToolBlock.svelte";
import type { AssistSession } from "../lib/assist-session.svelte";
import type { Reply as ReplyModel } from "../lib/conversation";
import { reply } from "./fixtures";

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

type Card = Extract<PageAssistBlockV1, { kind: "tool" }>;

/** A read of one mail. Its name is the fixed one; the label Rust sends is not what shows. */
function card(tool: Partial<PageAssistToolV1> = {}): Card {
  return {
    kind: "tool",
    tool: {
      name: "mail_read",
      source: "mail",
      risk: "read_private",
      label: "Read a message",
      rows: [{ label: "From", value: "Ann" }],
      body: null,
      state: "asking",
      ...tool,
    },
  };
}

const session = {
  space: "space-1",
  arrivals: {},
  styles: null,
  mailPresets: {},
  conversation: { id: "chat" },
  decide: vi.fn(),
} as unknown as AssistSession;

const placed: Element[] = [];

beforeEach(async () => {
  await applyLanguage("en");
});

afterEach(() => {
  for (const element of placed.splice(0)) element.remove();
});

function mount(tool: Partial<PageAssistToolV1> = {}) {
  return render(ToolBlock, {
    props: { block: card(tool), reply: 2, index: 1, inert: false, session },
  });
}

/** A reply with these blocks, drawn as the chat draws it. */
function listed(blocks: PageAssistBlockV1[]) {
  return render(Reply, {
    props: {
      reply: reply(2, blocks) as ReplyModel,
      session,
      latest: true,
      onwork: () => {},
    },
  });
}

const heading = (name: string) => page.getByRole("heading", { name, exact: true });
const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return {
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
  };
};

test("a call keeps its fixed name while asking, running, done and failed", async () => {
  const screen = await mount();
  await expect.element(heading("Read an email")).toBeVisible();
  await expect.element(page.getByText("Read a message", { exact: true })).not.toBeInTheDocument();
  for (const state of ["running", "done", "failed"] as const) {
    await screen.rerender({ block: card({ state }) });
    await expect.element(heading("Read an email")).toBeVisible();
    expect(screen.container.querySelector("section")?.getAttribute("aria-label")).toBe(
      "Read an email",
    );
  }
});

test("a tool name the table does not know reads as a tool to use", async () => {
  await mount({ name: "no_such_tool" });
  await expect.element(heading("Use a tool")).toBeVisible();
});

test("a failed call says Did not work, and its reason on the line under the word", async () => {
  const screen = await mount({ state: "failed", reason: "not_found" });
  await expect.element(page.getByText("Did not work", { exact: true })).toBeVisible();
  await expect.element(page.getByText("Not found.", { exact: true })).toBeVisible();
  // The closed code `invalid` reads as the argument sentence.
  await screen.rerender({ block: card({ state: "failed", reason: "invalid" }) });
  await expect
    .element(page.getByText("The call was wrong; the AI tries again.", { exact: true }))
    .toBeVisible();
});

test("a reason shows only on a failed call that has one", async () => {
  const screen = await mount({ state: "failed", reason: null });
  expect(screen.container.querySelector(".reason")).toBeNull();
  await screen.rerender({ block: card({ state: "done", reason: "not_found" }) });
  expect(screen.container.querySelector(".reason")).toBeNull();
  await expect.element(page.getByText("Done", { exact: true })).toBeVisible();
});

test("a failed call with its reason keeps the card and the block below in place", async () => {
  const screen = await mount();
  const below = document.createElement("div");
  below.textContent = "below";
  below.style.cssText = "block-size: 40px; inline-size: 360px;";
  placed.push(below);
  screen.container.style.inlineSize = "360px";
  screen.container.after(below);
  const section = screen.container.querySelector("section") as HTMLElement;
  const measure = () => ({ card: rect(section), below: rect(below) });
  const before = measure();

  const states: Partial<PageAssistToolV1>[] = [
    { state: "running" },
    { state: "done" },
    { state: "failed", reason: "not_found" },
    { state: "failed", reason: null },
    { state: "asking" },
  ];
  for (const tool of states) {
    await screen.rerender({ block: card(tool) });
    await frame();
    expect(measure(), JSON.stringify(tool)).toEqual(before);
  }
});

test("a failed call followed by the same tool shows one card, the good one", async () => {
  const screen = await listed([
    card({ state: "failed", reason: "not_found" }),
    card({ state: "done" }),
  ]);
  const cards = screen.container.querySelectorAll("section.tool");
  expect(cards).toHaveLength(1);
  expect(cards[0]?.getAttribute("data-state")).toBe("done");
  await expect.element(heading("Read an email")).toBeVisible();
  await expect.element(page.getByText("Did not work", { exact: true })).not.toBeInTheDocument();
});

test("a failed call followed by another tool keeps both cards", async () => {
  const screen = await listed([
    card({ state: "failed", reason: "not_found" }),
    card({ name: "mail_search", state: "done" }),
  ]);
  expect(screen.container.querySelectorAll("section.tool")).toHaveLength(2);
  await expect.element(page.getByText("Did not work", { exact: true })).toBeVisible();
  await expect.element(heading("Search your mail")).toBeVisible();
});

test("a failed call with nothing after it is still shown, with its reason", async () => {
  const screen = await listed([card({ state: "failed", reason: "unavailable" })]);
  expect(screen.container.querySelectorAll("section.tool")).toHaveLength(1);
  await expect.element(page.getByText("Not available right now.", { exact: true })).toBeVisible();
});
