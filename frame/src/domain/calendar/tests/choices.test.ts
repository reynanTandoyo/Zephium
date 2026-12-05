import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  calendarGroups,
  defaultCalendarId,
  lastAccount,
  lastCalendarOf,
  rememberCalendar,
  type CalendarAccountLike,
  type CalendarLike,
} from "../index";

const STORAGE_KEY = "zephium.calendar.last.v1";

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

describe("calendar choices", () => {
  let storage: Storage;

  beforeEach(() => {
    storage = createMemoryStorage();
    vi.stubGlobal("localStorage", storage);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  const accounts: CalendarAccountLike[] = [
    { id: "acc-1", name: "Work", username: "alice@work.example" },
    { id: "acc-2", name: "Personal", username: "   " },
    { id: "acc-3", name: "Empty Account", username: "empty@example.com" },
  ];

  const calendars: CalendarLike[] = [
    { id: "c-1", account_id: "acc-1", name: "Default", color: "#3b82f6", read_only: false },
    { id: "c-ro", account_id: "acc-1", name: "Holidays", color: "#10b981", read_only: true },
    { id: "c-2", account_id: "acc-2", name: "Default", color: "#f59e0b", read_only: false },
    { id: "c-3", account_id: "acc-3", name: "Subscribed", color: null, read_only: true },
  ];

  it("groups writable calendars by account, keeps account order, drops empty groups and read-only calendars", () => {
    const groups = calendarGroups(accounts, calendars);
    expect(groups).toEqual([
      {
        account: { id: "acc-1", label: "alice@work.example" },
        calendars: [{ id: "c-1", name: "Default", color: "#3b82f6" }],
      },
      {
        account: { id: "acc-2", label: "Personal" },
        calendars: [{ id: "c-2", name: "Default", color: "#f59e0b" }],
      },
    ]);
  });

  it("remembers last used calendar per account and prefers it as default", () => {
    const groups = calendarGroups(accounts, calendars);
    expect(defaultCalendarId(groups)).toBe("c-1");
    expect(lastAccount()).toBeNull();

    rememberCalendar("acc-2", "c-2");
    expect(lastAccount()).toBe("acc-2");
    expect(lastCalendarOf("acc-2")).toBe("c-2");
    expect(defaultCalendarId(groups)).toBe("c-2");
  });

  it("falls back to first calendar when remembered calendar vanished or became read-only", () => {
    const groups = calendarGroups(accounts, calendars);
    rememberCalendar("acc-2", "c-missing");
    expect(defaultCalendarId(groups)).toBe("c-1");
    expect(defaultCalendarId([])).toBeNull();
  });

  it("survives corrupt or throwing localStorage and caps at 32 accounts", () => {
    storage.setItem(STORAGE_KEY, "{broken");
    expect(lastAccount()).toBeNull();
    expect(lastCalendarOf("acc-1")).toBeNull();

    for (let i = 0; i < 40; i++) {
      rememberCalendar(`acc-${i}`, `cal-${i}`);
    }
    const raw = JSON.parse(storage.getItem(STORAGE_KEY) ?? "{}") as {
      byAccount: Record<string, string>;
    };
    expect(Object.keys(raw.byAccount).length).toBe(32);
    expect(lastAccount()).toBe("acc-39");

    vi.stubGlobal("localStorage", {
      ...createMemoryStorage(),
      getItem() {
        throw new Error("denied");
      },
      setItem() {
        throw new Error("quota");
      },
    });
    expect(() => rememberCalendar("acc-1", "c-1")).not.toThrow();
    expect(lastAccount()).toBeNull();
    expect(lastCalendarOf("acc-1")).toBeNull();
  });
});
