import { afterEach, beforeEach, expect, test, vi } from "vitest";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const KEY = "zephium.rail.dock-fold.v1";

async function run() {
  vi.resetModules();
  const fold = await import("../lib/dock-fold.svelte");
  const { remembered } = await import("$domain/remembered");
  return { ...fold, remembered };
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  native.stored = null;
  native.readable = true;
  native.writes.length = 0;
});

afterEach(() => vi.useRealTimers());

test("the extensions and Essentials show by default", async () => {
  const { dockFold, DOCK_FOLD_KEY } = await run();
  expect(DOCK_FOLD_KEY).toBe(KEY);
  expect(dockFold.folded).toBe(false);
});

test("a fold chosen in one run is still folded in the next", async () => {
  const first = await run();
  first.dockFold.toggle();
  expect(first.dockFold.folded).toBe(true);
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored!)).toEqual({ [KEY]: "folded" });

  const second = await run();
  expect(second.dockFold.folded).toBe(false);
  await second.remembered.settled();
  expect(second.dockFold.folded).toBe(true);
  second.dockFold.toggle();
  expect(second.dockFold.folded).toBe(false);
});

test("an unreadable native value shows them", async () => {
  native.readable = false;
  const { dockFold, remembered } = await run();
  await remembered.settled();
  expect(dockFold.folded).toBe(false);
});
