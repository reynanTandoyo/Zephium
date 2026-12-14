import { afterEach, beforeEach, expect, test, vi } from "vitest";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const KEY = "zephium.mail.sidebar.v1";

async function run() {
  vi.resetModules();
  const sidebar = await import("../sidebar.svelte");
  const { remembered } = await import("$domain/remembered");
  return { ...sidebar, remembered };
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  native.stored = null;
  native.readable = true;
  native.writes.length = 0;
});

afterEach(() => vi.useRealTimers());

test("the full folder column shows by default", async () => {
  const { mailSidebar, MAIL_SIDEBAR_KEY } = await run();
  expect(MAIL_SIDEBAR_KEY).toBe(KEY);
  expect(mailSidebar.compact).toBe(false);
});

test("the folded rail is still folded in the next run", async () => {
  const first = await run();
  first.mailSidebar.toggle();
  expect(first.mailSidebar.compact).toBe(true);
  await vi.advanceTimersByTimeAsync(300);
  expect(JSON.parse(native.stored!)).toEqual({ [KEY]: "compact" });

  const second = await run();
  expect(second.mailSidebar.compact).toBe(false);
  await second.remembered.settled();
  expect(second.mailSidebar.compact).toBe(true);
  second.mailSidebar.toggle();
  expect(second.mailSidebar.compact).toBe(false);
});

test("an unreadable or unknown stored value shows the full column", async () => {
  native.readable = false;
  const broken = await run();
  await broken.remembered.settled();
  expect(broken.mailSidebar.compact).toBe(false);

  native.readable = true;
  native.stored = JSON.stringify({ [KEY]: "sideways" });
  const unknown = await run();
  await unknown.remembered.settled();
  expect(unknown.mailSidebar.compact).toBe(false);
});
