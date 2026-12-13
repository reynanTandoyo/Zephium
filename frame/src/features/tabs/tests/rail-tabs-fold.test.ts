import { afterEach, beforeEach, expect, test, vi } from "vitest";

const KEY = "zephium.rail.tabs-fold.v1";

function memory(seed?: Record<string, string>): Storage & { held: Map<string, string> } {
  const held = new Map<string, string>(Object.entries(seed ?? {}));
  return {
    held,
    get length() {
      return held.size;
    },
    key: (index) => [...held.keys()][index] ?? null,
    getItem: (key) => held.get(key) ?? null,
    setItem: (key, value) => void held.set(key, value),
    removeItem: (key) => void held.delete(key),
    clear: () => held.clear(),
  };
}

async function load() {
  vi.resetModules();
  return import("../lib/rail-tabs-fold.svelte");
}

beforeEach(() => {
  vi.stubGlobal("localStorage", memory());
});

afterEach(() => {
  vi.unstubAllGlobals();
});

test("the tabs show by default", async () => {
  const { railTabsFold, RAIL_TABS_FOLD_KEY } = await load();
  expect(RAIL_TABS_FOLD_KEY).toBe(KEY);
  expect(railTabsFold.folded).toBe(false);
});

test("a stored fold is read back", async () => {
  vi.stubGlobal("localStorage", memory({ [KEY]: "folded" }));
  const { railTabsFold } = await load();
  expect(railTabsFold.folded).toBe(true);
});

test("an unknown stored value shows the tabs", async () => {
  vi.stubGlobal("localStorage", memory({ [KEY]: "whatever" }));
  const { railTabsFold } = await load();
  expect(railTabsFold.folded).toBe(false);
});

test("toggling writes folded, then shown", async () => {
  const storage = memory();
  vi.stubGlobal("localStorage", storage);
  const { railTabsFold } = await load();
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(true);
  expect(storage.held.get(KEY)).toBe("folded");
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(false);
  expect(storage.held.get(KEY)).toBe("shown");
});

test("broken storage shows the tabs and the toggle still flips in memory", async () => {
  const broken = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
  };
  vi.stubGlobal("localStorage", broken);
  const { railTabsFold } = await load();
  expect(railTabsFold.folded).toBe(false);
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(true);
  railTabsFold.toggle();
  expect(railTabsFold.folded).toBe(false);
});
