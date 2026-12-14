import { afterEach, beforeEach, expect, test, vi } from "vitest";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const PROFILE = "0f3c9e1a-77d2-4c1b-8d1e-aa11bb22cc33";
const OTHER = "9a8b7c6d-1111-2222-3333-444455556666";

/** One run of the app: a fresh module, reading what the last run stored. */
async function run() {
  vi.resetModules();
  const { remembered } = await import("$domain/remembered");
  const { webPanels } = await import("../index");
  await remembered.settled();
  return { remembered, webPanels };
}

beforeEach(() => {
  vi.stubGlobal("addEventListener", () => {});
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

test("a pinned site comes back in the next run, for its profile only", async () => {
  const first = await run();
  expect(first.webPanels.pin(PROFILE, "https://chat.example.com/room#top", "Chat")).toBe("added");
  expect(first.webPanels.list(PROFILE)).toEqual([
    { url: "https://chat.example.com/room", title: "Chat" },
  ]);
  await vi.advanceTimersByTimeAsync(300);
  const stored = JSON.parse(native.stored ?? "{}") as Record<string, string>;
  expect(Object.keys(stored)).toEqual([`zephium.webpanels.v1:${PROFILE}`]);

  const second = await run();
  expect(second.webPanels.list(PROFILE)).toEqual([
    { url: "https://chat.example.com/room", title: "Chat" },
  ]);
  expect(second.webPanels.list(OTHER)).toEqual([]);
});

test("pinning twice keeps one entry and unpinning the last forgets the key", async () => {
  const { webPanels } = await run();
  webPanels.pin(PROFILE, "https://a.example/", "A");
  expect(webPanels.pin(PROFILE, "https://a.example/", "A")).toBe("exists");
  expect(webPanels.list(PROFILE)).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(300);
  webPanels.unpin(PROFILE, "https://a.example/");
  expect(webPanels.list(PROFILE)).toEqual([]);
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored ?? "{}")).toEqual({});
});

test("a list kept by two profiles stays apart and within the remembered bounds", async () => {
  const { webPanels } = await run();
  for (let n = 0; n < 8; n++) webPanels.pin(PROFILE, `https://site${n}.example/`, `Site ${n}`);
  expect(webPanels.pin(PROFILE, "https://ninth.example/", "Ninth")).toBe("full");
  webPanels.pin(OTHER, "https://other.example/", "Other");
  await vi.advanceTimersByTimeAsync(300);
  const stored = JSON.parse(native.stored ?? "{}") as Record<string, string>;
  expect(Object.keys(stored).sort()).toEqual(
    [`zephium.webpanels.v1:${OTHER}`, `zephium.webpanels.v1:${PROFILE}`].sort(),
  );
  for (const text of Object.values(stored)) expect(text.length).toBeLessThanOrEqual(4096);
  expect(webPanels.list(PROFILE)).toHaveLength(8);
  expect(webPanels.list(OTHER)).toHaveLength(1);
});

test("an address that is not a web page is never pinned", async () => {
  const { webPanels } = await run();
  expect(webPanels.pin(PROFILE, "javascript:alert(1)", "x")).toBe("invalid");
  expect(webPanels.pin(PROFILE, "file:///c:/x", "x")).toBe("invalid");
  expect(webPanels.list(PROFILE)).toEqual([]);
  await vi.advanceTimersByTimeAsync(300);
  expect(native.set).not.toHaveBeenCalled();
});
