import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { askStatus } from "$domain/ai";
import * as tools from "$session/tools.svelte";
import { emitNativeEvent } from "$shared/testing/native-events";
import ToolShelf from "../components/ToolShelf.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    profilesGet: async () => ({ status: "ok" as const, data: null }),
    settingGet: async () => null,
  });
});

const strip = (running: boolean, waiting = false) =>
  emitNativeEvent("pageAssistChanged", {
    kind: { type: "tabs", tabs: [{ id: "c1", title: "Mail", running, waiting }] },
  });

let stop: () => void;
beforeEach(async () => {
  stop = await askStatus.start();
});
afterEach(() => {
  tools.close();
  emitNativeEvent("pageAssistChanged", { kind: { type: "invalidated" } });
  stop();
});

const marks = (root: HTMLElement) =>
  [".case", ".shelf-item"].map(
    (at) => root.querySelector(`${at} [data-ask]`)?.getAttribute("data-ask") ?? null,
  );

test("the case and the Ask Zephium row say works, waits and done, and nothing moves", async () => {
  const screen = await render(ToolShelf);
  const trigger = screen.container.querySelector<HTMLElement>(".case")!;
  const size = () => {
    const { width, height } = trigger.getBoundingClientRect();
    return [width, height];
  };
  const bare = size();
  expect(marks(screen.container)).toEqual([null, null]);

  for (const [state, words, running, waiting] of [
    ["running", "Answering", true, false],
    ["waiting", "Waiting for you", true, true],
    ["done", "Answer is ready", false, false],
  ] as const) {
    strip(running, waiting);
    await expect.poll(() => marks(screen.container)).toEqual([state, state]);
    expect(trigger.getAttribute("aria-label")).toContain(words);
    expect(screen.container.querySelector(".shelf-item")!.textContent).toContain(words);
    expect(size()).toEqual(bare);
  }
});

test("no mark while Ask Zephium is open", async () => {
  const screen = await render(ToolShelf);
  strip(true);
  await expect.poll(() => marks(screen.container)).toEqual(["running", "running"]);
  tools.open("ai");
  await expect.poll(() => marks(screen.container)).toEqual([null, null]);
});
