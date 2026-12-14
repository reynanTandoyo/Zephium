import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { remembered } from "$domain/remembered";
import {
  calendarGroups,
  defaultCalendarId,
  lastAccount,
  lastCalendarOf,
  rememberCalendar,
  type CalendarAccountLike,
  type CalendarLike,
} from "../index";

const native = await vi.hoisted(async () =>
  (await import("$shared/testing/remembered-native")).createRememberedNative(),
);
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({ settingGet: native.get, settingSet: native.set });
});

const STORAGE_KEY = "zephium.calendar.last.v1";

/** The next run of the app: memory is gone, native keeps what it stored. */
async function restart() {
  await vi.advanceTimersByTimeAsync(300);
  remembered.dispose();
  await remembered.settled();
}

describe("calendar choices", () => {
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

  it("a remembered calendar is still the default in the next run", async () => {
    const groups = calendarGroups(accounts, calendars);
    rememberCalendar("acc-2", "c-2");
    await restart();
    expect(lastAccount()).toBe("acc-2");
    expect(lastCalendarOf("acc-2")).toBe("c-2");
    expect(defaultCalendarId(groups)).toBe("c-2");
  });

  it("survives a corrupt or unreadable stored value and caps at 32 accounts", async () => {
    native.stored = JSON.stringify({ [STORAGE_KEY]: "{broken" });
    await remembered.settled();
    expect(lastAccount()).toBeNull();
    expect(lastCalendarOf("acc-1")).toBeNull();

    for (let i = 0; i < 40; i++) {
      rememberCalendar(`acc-${i}`, `cal-${i}`);
    }
    await vi.advanceTimersByTimeAsync(300);
    const stored = JSON.parse(native.stored ?? "{}") as Record<string, string>;
    const raw = JSON.parse(stored[STORAGE_KEY] ?? "{}") as {
      byAccount: Record<string, string>;
    };
    expect(Object.keys(raw.byAccount).length).toBe(32);
    expect(lastAccount()).toBe("acc-39");

    native.stored = null;
    native.readable = false;
    remembered.dispose();
    await remembered.settled();
    expect(lastAccount()).toBeNull();
    expect(lastCalendarOf("acc-1")).toBeNull();
    expect(() => rememberCalendar("acc-1", "c-1")).not.toThrow();
    expect(lastCalendarOf("acc-1")).toBe("c-1");
  });
});
