import { afterEach, beforeEach, expect, test, vi } from "vitest";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const KEY = "zephium.rail.tabs-fold.v1";
const hooks = new Map<string, (() => void)[]>();

/** One run of the app: a fresh module, reading what the last run stored. */
async function run() {
  vi.resetModules();
  const { remembered } = await import("../index");
  return remembered;
}

beforeEach(() => {
  hooks.clear();
  vi.stubGlobal("addEventListener", (type: string, handler: () => void) => {
    hooks.set(type, [...(hooks.get(type) ?? []), handler]);
  });
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  native.stored = null;
  native.readable = true;
  native.writable = true;
  native.accepting = true;
  native.writes.length = 0;
  native.get.mockClear();
  native.set.mockClear();
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("nothing is remembered on a first run", async () => {
  const remembered = await run();
  expect(remembered.get(KEY)).toBeNull();
  await remembered.settled();
  expect(remembered.get(KEY)).toBeNull();
  expect(native.set).not.toHaveBeenCalled();
});

test("a value set in one run is read in the next", async () => {
  const first = await run();
  first.set(KEY, "folded");
  expect(first.get(KEY)).toBe("folded");
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored ?? "{}")).toEqual({ [KEY]: "folded" });

  const second = await run();
  expect(second.get(KEY)).toBeNull();
  await second.settled();
  expect(second.get(KEY)).toBe("folded");
});

test("changes in a burst are written once, after a pause", async () => {
  const remembered = await run();
  await remembered.settled();
  remembered.set(KEY, "folded");
  remembered.set("a.b", "1");
  remembered.set(KEY, "shown");
  await vi.advanceTimersByTimeAsync(299);
  expect(native.set).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect(native.set).toHaveBeenCalledTimes(1);
  expect(JSON.parse(native.writes[0]!)).toEqual({ [KEY]: "shown", "a.b": "1" });
});

test("a write keeps keys another window stored meanwhile", async () => {
  const remembered = await run();
  await remembered.settled();
  native.stored = JSON.stringify({ "other.window": "kept" });
  remembered.set(KEY, "folded");
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored)).toEqual({ "other.window": "kept", [KEY]: "folded" });
});

test("remove forgets a value, here and in the next run", async () => {
  native.stored = JSON.stringify({ [KEY]: "folded", keep: "x" });
  const first = await run();
  await first.settled();
  first.remove(KEY);
  expect(first.get(KEY)).toBeNull();
  await vi.advanceTimersByTimeAsync(300);
  const second = await run();
  await second.settled();
  expect(second.get(KEY)).toBeNull();
  expect(second.get("keep")).toBe("x");
});

test("a change made before the first read settles wins over the stored value", async () => {
  native.stored = JSON.stringify({ [KEY]: "folded" });
  const remembered = await run();
  remembered.set(KEY, "shown");
  await remembered.settled();
  expect(remembered.get(KEY)).toBe("shown");
  expect(JSON.parse(native.stored)).toEqual({ [KEY]: "shown" });
});

test("a hidden page sends its changes at once", async () => {
  const remembered = await run();
  await remembered.settled();
  remembered.set(KEY, "folded");
  expect(native.set).not.toHaveBeenCalled();
  for (const handler of hooks.get("pagehide") ?? []) handler();
  expect(native.set).toHaveBeenCalledTimes(1);
  expect(JSON.parse(native.writes[0]!)).toEqual({ [KEY]: "folded" });
});

test.each([
  ["a read that fails", () => (native.readable = false)],
  ["a stored value that is not JSON", () => (native.stored = "{broken")],
  ["a stored array", () => (native.stored = '["folded"]')],
  ["a stored string", () => (native.stored = '"folded"')],
  ["a stored value of the wrong type", () => (native.stored = `{"${KEY}":1}`)],
  ["a stored key Rust would refuse", () => (native.stored = '{"Bad Key":"x"}')],
])("%s leaves the defaults", async (_name, prepare) => {
  prepare();
  const remembered = await run();
  await remembered.settled();
  expect(remembered.get(KEY)).toBeNull();
  expect(remembered.get("Bad Key")).toBeNull();
});

test("a failed read does not overwrite what native holds", async () => {
  native.stored = JSON.stringify({ keep: "x" });
  native.readable = false;
  const remembered = await run();
  await remembered.settled();
  remembered.set(KEY, "folded");
  await vi.advanceTimersByTimeAsync(300);
  expect(native.set).not.toHaveBeenCalled();
  expect(remembered.get(KEY)).toBe("folded");
  expect(native.stored).toBe(JSON.stringify({ keep: "x" }));
});

test("a refused or failing write keeps the value in memory", async () => {
  const remembered = await run();
  await remembered.settled();
  native.accepting = false;
  remembered.set(KEY, "folded");
  await vi.advanceTimersByTimeAsync(300);
  expect(native.set).toHaveBeenCalledTimes(1);
  expect(remembered.get(KEY)).toBe("folded");
  native.accepting = true;
  native.writable = false;
  remembered.set("a.b", "1");
  await vi.advanceTimersByTimeAsync(300);
  expect(remembered.get("a.b")).toBe("1");
  expect(native.stored).toBeNull();
  // A later change retries everything still unsaved.
  native.writable = true;
  remembered.set("c.d", "2");
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored ?? "{}")).toEqual({ [KEY]: "folded", "a.b": "1", "c.d": "2" });
});

test("a key or value Rust would refuse is not kept or sent", async () => {
  const remembered = await run();
  await remembered.settled();
  remembered.set("Upper", "x");
  remembered.set("has space", "x");
  remembered.set("a".repeat(65), "x");
  remembered.set("big", "x".repeat(4097));
  remembered.remove("Upper");
  await vi.advanceTimersByTimeAsync(300);
  expect(native.set).not.toHaveBeenCalled();
  expect(remembered.get("big")).toBeNull();
  remembered.set("a".repeat(64), "x".repeat(4096));
  await vi.advanceTimersByTimeAsync(300);
  expect(native.set).toHaveBeenCalledTimes(1);
});

test("the stored value stays within the entry and size bounds, dropping the oldest", async () => {
  const remembered = await run();
  await remembered.settled();
  for (let index = 0; index < 70; index += 1) remembered.set(`key-${index}`, "v");
  await vi.advanceTimersByTimeAsync(300);
  let stored = JSON.parse(native.stored!) as Record<string, string>;
  expect(Object.keys(stored)).toHaveLength(64);
  expect(stored["key-69"]).toBe("v");
  expect(stored["key-0"]).toBeUndefined();

  for (let index = 0; index < 6; index += 1) remembered.set(`big-${index}`, "x".repeat(4000));
  await vi.advanceTimersByTimeAsync(300);
  expect(new TextEncoder().encode(native.stored!).length).toBeLessThanOrEqual(16 * 1024);
  stored = JSON.parse(native.stored!) as Record<string, string>;
  expect(stored["big-5"]).toBe("x".repeat(4000));
});
