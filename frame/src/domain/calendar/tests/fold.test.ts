import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CalendarFold, calendarFold } from "../index";

const STORAGE_KEY = "zephium.calendar.accounts.v1";

function createMemoryStorage(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear() {
      map.clear();
    },
    getItem(key: string) {
      return map.has(key) ? (map.get(key) ?? null) : null;
    },
    key(index: number) {
      return Array.from(map.keys())[index] ?? null;
    },
    removeItem(key: string) {
      map.delete(key);
    },
    setItem(key: string, value: string) {
      map.set(key, String(value));
    },
  };
}

describe("CalendarFold", () => {
  let storage: Storage;

  beforeEach(() => {
    storage = createMemoryStorage();
    vi.stubGlobal("localStorage", storage);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("saves toggled ids and restores them in a new instance", () => {
    const first = new CalendarFold();
    expect(first.isCollapsed("acc-1")).toBe(false);

    first.toggle("acc-1");
    expect(first.isCollapsed("acc-1")).toBe(true);

    const second = new CalendarFold();
    expect(second.isCollapsed("acc-1")).toBe(true);
    expect(second.isCollapsed("acc-2")).toBe(false);

    second.toggle("acc-1");
    expect(second.isCollapsed("acc-1")).toBe(false);

    const third = new CalendarFold();
    expect(third.isCollapsed("acc-1")).toBe(false);
  });

  it("returns an empty state on corrupt JSON or non-array data", () => {
    storage.setItem(STORAGE_KEY, "{not valid json");
    expect(new CalendarFold().collapsed.size).toBe(0);

    storage.setItem(STORAGE_KEY, JSON.stringify({ a: 1 }));
    expect(new CalendarFold().collapsed.size).toBe(0);

    storage.setItem(STORAGE_KEY, JSON.stringify([123, null, "acc-ok", true]));
    const restored = new CalendarFold();
    expect(restored.isCollapsed("acc-ok")).toBe(true);
    expect(restored.collapsed.size).toBe(1);
  });

  it("does not throw when localStorage throws", () => {
    vi.stubGlobal("localStorage", {
      ...createMemoryStorage(),
      getItem() {
        throw new Error("denied");
      },
      setItem() {
        throw new Error("quota");
      },
    });

    const fold = new CalendarFold();
    expect(fold.collapsed.size).toBe(0);
    expect(() => fold.toggle("acc-1")).not.toThrow();
    expect(fold.isCollapsed("acc-1")).toBe(true);
  });

  it("caps stored and loaded ids at 64", () => {
    const many = Array.from({ length: 80 }, (_, i) => `acc-${i}`);
    storage.setItem(STORAGE_KEY, JSON.stringify(many));

    const loaded = new CalendarFold();
    expect(loaded.collapsed.size).toBe(64);
    expect(loaded.isCollapsed("acc-0")).toBe(true);
    expect(loaded.isCollapsed("acc-63")).toBe(true);
    expect(loaded.isCollapsed("acc-64")).toBe(false);

    loaded.toggle("acc-extra");
    expect(loaded.collapsed.size).toBe(64);
    expect(loaded.isCollapsed("acc-extra")).toBe(true);
    const saved = JSON.parse(storage.getItem(STORAGE_KEY) ?? "[]") as string[];
    expect(saved.length).toBe(64);
  });

  it("exports a shared calendarFold instance", () => {
    expect(calendarFold).toBeInstanceOf(CalendarFold);
  });
});
