import { beforeEach, expect, it, vi } from "vitest";
import type { PageAssistChangedV1, PageAssistTabV1 } from "$shared/ipc/bindings";

// T-1449: whether the AI works, waits or is done, read from Rust's chat strip.
// The native event bus is mocked, so the module runs in the node environment.
const bus = vi.hoisted(() => ({
  listeners: new Set<(event: { payload: unknown }) => void>(),
}));
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    pageAssistChanged: {
      listen: (listener: (event: { payload: unknown }) => void) => {
        bus.listeners.add(listener);
        return Promise.resolve(() => {
          bus.listeners.delete(listener);
        });
      },
    },
  },
}));

beforeEach(() => {
  vi.resetModules();
  bus.listeners.clear();
});

/** A fresh module, started, so no state is carried from one test to the next. */
async function started() {
  const { askStatus } = await import("../ask-status.svelte");
  await askStatus.start();
  return askStatus;
}

/** Sends an event to every listener, as Rust does; conversation-wide events use reply 0. */
function emit(kind: PageAssistChangedV1["kind"], reply = 0) {
  const payload: PageAssistChangedV1 = {
    space: "space",
    conversation: "chat",
    reply,
    seq: reply,
    kind,
  };
  for (const listener of bus.listeners) listener({ payload });
}

function chat(id: string, flags: { running?: boolean; waiting?: boolean } = {}): PageAssistTabV1 {
  return {
    id,
    title: id,
    running: flags.running ?? false,
    waiting: flags.waiting ?? false,
    pinned: false,
    permission: "always_ask",
  };
}

function strip(...tabs: PageAssistTabV1[]) {
  emit({ type: "tabs", tabs });
}

it("shows nothing before Rust reports a strip, and nothing while every chat is idle", async () => {
  const askStatus = await started();
  expect(askStatus.state()).toBeNull();
  strip(chat("a"), chat("b"));
  expect(askStatus.state()).toBeNull();
});

it("shows running while a chat answers, and done once it ends", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }));
  expect(askStatus.state()).toBe("running");
  strip(chat("a"));
  expect(askStatus.state()).toBe("done");
});

it("shows waiting while a chat waits for the person, and done once it is answered", async () => {
  const askStatus = await started();
  strip(chat("a", { waiting: true }));
  expect(askStatus.state()).toBe("waiting");
  strip(chat("a"));
  expect(askStatus.state()).toBe("done");
});

it("shows waiting before running, whichever chat does which", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }), chat("b", { waiting: true }));
  expect(askStatus.state()).toBe("waiting");
  strip(chat("a", { waiting: true }), chat("b", { running: true }));
  expect(askStatus.state()).toBe("waiting");
  strip(chat("a"), chat("b", { running: true }));
  expect(askStatus.state()).toBe("running");
});

it("shows done only when no chat answers or waits any more", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }), chat("b", { running: true }));
  strip(chat("a"), chat("b", { running: true }));
  expect(askStatus.state()).toBe("running");
  strip(chat("a"), chat("b"));
  expect(askStatus.state()).toBe("done");
});

it("keeps done until seen, and a new answer shows running again", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }));
  strip(chat("a"));
  strip(chat("a"));
  expect(askStatus.state()).toBe("done");
  askStatus.seen();
  expect(askStatus.state()).toBeNull();
  strip(chat("a", { running: true }));
  expect(askStatus.state()).toBe("running");
  strip(chat("a"));
  expect(askStatus.state()).toBe("done");
});

it("still shows done when an answer ends after the person has seen the one before", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }));
  askStatus.seen();
  expect(askStatus.state()).toBe("running");
  strip(chat("a"));
  expect(askStatus.state()).toBe("done");
});

it("takes only the chat strip: a reply's done does not end the state", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }));
  emit({ type: "done", cost: null }, 2);
  expect(askStatus.state()).toBe("running");
});

it("an invalidated event clears running, waiting and done alike", async () => {
  const askStatus = await started();
  strip(chat("a", { running: true }));
  emit({ type: "invalidated" });
  expect(askStatus.state()).toBeNull();
  strip(chat("a", { waiting: true }));
  emit({ type: "invalidated" });
  expect(askStatus.state()).toBeNull();
  strip(chat("a", { running: true }));
  strip(chat("a"));
  expect(askStatus.state()).toBe("done");
  emit({ type: "invalidated" });
  expect(askStatus.state()).toBeNull();
  // After the clear, an idle strip is not an end: there is no answer to be done.
  strip(chat("a"));
  expect(askStatus.state()).toBeNull();
});

it("stops listening when the function start returned is called", async () => {
  const { askStatus } = await import("../ask-status.svelte");
  const stop = await askStatus.start();
  stop();
  expect(bus.listeners.size).toBe(0);
  strip(chat("a", { running: true }));
  expect(askStatus.state()).toBeNull();
});
