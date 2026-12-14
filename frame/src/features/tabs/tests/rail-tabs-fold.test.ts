import { afterEach, beforeEach, expect, test, vi } from "vitest";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const KEY = "zephium.rail.tabs-fold.v1";

/** One run of the app: fresh modules over whatever native stored. */
async function run() {
  vi.resetModules();
  const fold = await import("../lib/rail-tabs-fold.svelte");
  const { remembered } = await import("$domain/remembered");
  return { ...fold, remembered };
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  native.stored = null;
  native.readable = true;
  native.writable = true;
  native.accepting = true;
  native.writes.length = 0;
});

afterEach(() => vi.useRealTimers());

test("the tabs show by default", async () => {
  const { railTabsFold, RAIL_TABS_FOLD_KEY } = await run();
  expect(RAIL_TABS_FOLD_KEY).toBe(KEY);
  expect(railTabsFold.folded).toBe(false);
});

test("a stored fold is read back once native answers", async () => {
  native.stored = JSON.stringify({ [KEY]: "folded" });
  const { railTabsFold, remembered } = await run();
  expect(railTabsFold.folded).toBe(false);
  await remembered.settled();
  expect(railTabsFold.folded).toBe(true);
});

test("an unknown stored value shows the tabs", async () => {
  native.stored = JSON.stringify({ [KEY]: "whatever" });
  const { railTabsFold, remembered } = await run();
  await remembered.settled();
  expect(railTabsFold.folded).toBe(false);
});

test("toggling stores folded, then shown", async () => {
  const { railTabsFold } = await run();
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(true);
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored!)).toEqual({ [KEY]: "folded" });
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(false);
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored!)).toEqual({ [KEY]: "shown" });
});

test("a fold chosen in one run is still folded in the next", async () => {
  const first = await run();
  first.railTabsFold.toggle();
  await vi.advanceTimersByTimeAsync(300);

  const second = await run();
  expect(second.railTabsFold.folded).toBe(false);
  await second.remembered.settled();
  expect(second.railTabsFold.folded).toBe(true);
});

test("a native read that fails shows the tabs and the toggle still flips in memory", async () => {
  native.readable = false;
  const { railTabsFold, remembered } = await run();
  await remembered.settled();
  expect(railTabsFold.folded).toBe(false);
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(true);
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(false);
});
