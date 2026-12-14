import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { remembered } from "$domain/remembered";
import { CalendarFold, calendarFold } from "../index";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const STORAGE_KEY = "zephium.calendar.accounts.v1";

/** The next run of the app: memory is gone, native keeps what it stored. */
async function restart() {
  await vi.advanceTimersByTimeAsync(300);
  remembered.dispose();
  await remembered.settled();
}

function seed(value: string) {
  native.stored = JSON.stringify({ [STORAGE_KEY]: value });
  remembered.dispose();
}

describe("CalendarFold", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    native.stored = null;
    native.readable = true;
    native.writable = true;
    native.writes.length = 0;
    remembered.dispose();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("saves toggled ids and a later run restores them", async () => {
    const fold = new CalendarFold();
    expect(fold.isCollapsed("acc-1")).toBe(false);

    fold.toggle("acc-1");
    expect(fold.isCollapsed("acc-1")).toBe(true);

    await restart();
    expect(fold.isCollapsed("acc-1")).toBe(true);
    expect(fold.isCollapsed("acc-2")).toBe(false);

    fold.toggle("acc-1");
    expect(fold.isCollapsed("acc-1")).toBe(false);

    await restart();
    expect(fold.isCollapsed("acc-1")).toBe(false);
  });

  it("starts empty on corrupt JSON or non-array data", async () => {
    for (const bad of ["{not valid json", JSON.stringify({ a: 1 })]) {
      seed(bad);
      await remembered.settled();
      expect(new CalendarFold().collapsed.size).toBe(0);
    }

    seed(JSON.stringify([123, null, "acc-ok", true]));
    await remembered.settled();
    const restored = new CalendarFold();
    expect(restored.isCollapsed("acc-ok")).toBe(true);
    expect(restored.collapsed.size).toBe(1);
  });

  it("starts empty when native cannot be read and the toggle still works", async () => {
    native.readable = false;
    await remembered.settled();
    const fold = new CalendarFold();
    expect(fold.collapsed.size).toBe(0);
    expect(() => fold.toggle("acc-1")).not.toThrow();
    expect(fold.isCollapsed("acc-1")).toBe(true);
  });

  it("caps stored and loaded ids at 64", async () => {
    seed(JSON.stringify(Array.from({ length: 80 }, (_, i) => `acc-${i}`)));
    await remembered.settled();

    const loaded = new CalendarFold();
    expect(loaded.collapsed.size).toBe(64);
    expect(loaded.isCollapsed("acc-0")).toBe(true);
    expect(loaded.isCollapsed("acc-63")).toBe(true);
    expect(loaded.isCollapsed("acc-64")).toBe(false);

    loaded.toggle("acc-extra");
    expect(loaded.collapsed.size).toBe(64);
    expect(loaded.isCollapsed("acc-extra")).toBe(true);
    await vi.advanceTimersByTimeAsync(300);
    const stored = JSON.parse(native.stored ?? "{}") as Record<string, string>;
    expect(JSON.parse(stored[STORAGE_KEY] ?? "[]") as string[]).toHaveLength(64);
  });

  it("exports a shared calendarFold instance", () => {
    expect(calendarFold).toBeInstanceOf(CalendarFold);
  });
});
