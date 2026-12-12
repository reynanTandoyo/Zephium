import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type {
  CalendarAccountV1,
  CalendarError,
  CalendarOccurrenceV1,
  CalendarV1,
} from "../../../shared/ipc/bindings";

const host = vi.hoisted(() => ({
  changed: null as null | (() => void),
  openRequested: null as null | (() => void),
  accounts: vi.fn(),
  calendars: vi.fn(),
  events: vi.fn(),
  setVisible: vi.fn(),
  create: vi.fn(),
  updateOccurrence: vi.fn(),
  deleteOccurrence: vi.fn(),
  sync: vi.fn(),
  open: vi.fn(),
  takeOpen: vi.fn(),
  signInFailed: vi.fn(),
  updatePassword: vi.fn(),
}));

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: host.accounts,
    calendarCalendars: host.calendars,
    calendarEvents: host.events,
    calendarSetVisible: host.setVisible,
    calendarCreateEvent: host.create,
    calendarUpdateOccurrence: host.updateOccurrence,
    calendarDeleteOccurrence: host.deleteOccurrence,
    calendarSync: host.sync,
    browserOpenMeetingUrl: host.open,
    calendarTakeOpenRequest: host.takeOpen,
    calendarSignInFailed: host.signInFailed,
    calendarUpdateCaldavPassword: host.updatePassword,
  });
});
vi.mock("$domain/surface", () => ({
  surface: { open: vi.fn() },
}));
vi.mock("$shared/ipc/native-events", () => ({
  events: {
    calendarChanged: {
      listen: (listener: () => void) => {
        host.changed = listener;
        return Promise.resolve(() => {
          host.changed = null;
        });
      },
    },
    calendarOpenRequested: {
      listen: (listener: () => void) => {
        host.openRequested = listener;
        return Promise.resolve(() => {
          host.openRequested = null;
        });
      },
    },
  },
}));

const { eventOpen } = await import("$domain/calendar-link");
const { init, dispose, setRange, refresh, ...store } = await import("../calendar.svelte");

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const err = (error: CalendarError) => ({ status: "error" as const, error });

const account: CalendarAccountV1 = {
  id: "a",
  kind: "caldav",
  name: "Work",
  server_url: "https://cal.example.com",
  username: "me",
};
const writable: CalendarV1 = {
  id: "c1",
  account_id: "a",
  url: "u",
  name: "Work",
  color: "#112233",
  read_only: false,
  visible: true,
};
const readOnly: CalendarV1 = { ...writable, id: "c2", read_only: true };
const occurrence = (uid: string): CalendarOccurrenceV1 => ({
  calendar_id: "c1",
  uid,
  recurrence_id: null,
  summary: uid,
  description: "",
  location: "",
  start: "2026-10-07T09:00:00",
  end: "2026-10-07T10:00:00",
  all_day: false,
  tzid: null,
  color: null,
  status: "confirmed",
  recurring: false,
  read_only: false,
  url: null,
  organizer: null,
  attendees: [],
  reminders: [],
});

const range = ["2026-10-04T22:00:00.000Z", "2026-10-11T22:00:00.000Z"] as const;

beforeEach(() => {
  host.accounts.mockResolvedValue(ok([account]));
  host.calendars.mockResolvedValue(ok([writable, readOnly]));
  host.events.mockResolvedValue(ok({ occurrences: [occurrence("a")], truncated: false }));
  host.takeOpen.mockResolvedValue(ok(null));
  host.signInFailed.mockResolvedValue(ok([]));
});
afterEach(() => {
  dispose();
  eventOpen.clear();
  vi.clearAllMocks();
});

test("loads accounts and calendars on init and events for the range", async () => {
  await init();
  expect(store.accounts()).toEqual([account]);
  expect(store.calendars()).toHaveLength(2);
  expect(store.writableCalendars().map((entry) => entry.id)).toEqual(["c1"]);
  expect(store.listState()).toBe("ready");
  expect(store.eventState()).toBe("idle");

  await setRange(...range);
  expect(host.events).toHaveBeenCalledWith(...range);
  expect(store.occurrences().map((entry) => entry.uid)).toEqual(["a"]);
  expect(store.eventState()).toBe("ready");
});

test("does not read the same range twice", async () => {
  await init();
  await setRange(...range);
  await setRange(...range);
  expect(host.events).toHaveBeenCalledTimes(1);
});

test("reads again when native says calendars changed", async () => {
  await init();
  await setRange(...range);
  host.events.mockResolvedValue(ok({ occurrences: [occurrence("b")], truncated: true }));
  host.changed!();
  await vi.waitFor(() => expect(store.occurrences().map((entry) => entry.uid)).toEqual(["b"]));
  expect(store.truncated()).toBe(true);
});

test("a failed read is a failed state with its reason, and the old events stay until a read succeeds", async () => {
  await init();
  await setRange(...range);
  host.events.mockResolvedValue(err("network"));
  await refresh();
  expect(store.eventState()).toBe("failed");
  expect(store.eventFault()).toBe("network");
  expect(store.occurrences()).toHaveLength(1);
  host.events.mockResolvedValue(ok({ occurrences: [], truncated: false }));
  await store.retry();
  expect(store.eventState()).toBe("ready");
  expect(store.eventFault()).toBeNull();
});

test("a thrown command is reported as unavailable, not as success", async () => {
  host.accounts.mockRejectedValue(new Error("no host"));
  await init();
  expect(store.listState()).toBe("failed");
  expect(store.listFault()).toBe("unavailable");
});

test("a newer read outranks a slower older one", async () => {
  await init();
  let release!: (value: unknown) => void;
  host.events.mockImplementationOnce(() => new Promise((resolve) => (release = resolve)));
  const slow = setRange("2026-01-01T00:00:00.000Z", "2026-01-08T00:00:00.000Z");
  host.events.mockResolvedValueOnce(ok({ occurrences: [occurrence("new")], truncated: false }));
  await setRange(...range);
  release(ok({ occurrences: [occurrence("old")], truncated: false }));
  await slow;
  expect(store.occurrences().map((entry) => entry.uid)).toEqual(["new"]);
});

test("a refused change shows nothing as done and does not read back", async () => {
  await init();
  await setRange(...range);
  host.create.mockResolvedValue(err("read_only"));
  const callsBefore = host.events.mock.calls.length;
  const result = await store.createEvent("c2", {
    summary: "x",
    description: "",
    location: "",
    start: "2026-10-07T09:00:00",
    end: "2026-10-07T10:00:00",
    all_day: false,
    tzid: "Europe/Berlin",
    rrule: null,
    reminders: [],
    url: null,
  });
  expect(result).toEqual({ ok: false, error: "read_only" });
  expect(host.events.mock.calls.length).toBe(callsBefore);
  expect(store.busy()).toBeNull();
});

test("an admitted change is read back before it is shown", async () => {
  await init();
  await setRange(...range);
  host.setVisible.mockResolvedValue(ok(null));
  host.events.mockResolvedValue(ok({ occurrences: [], truncated: false }));
  const result = await store.setVisible("c1", false);
  expect(result.ok).toBe(true);
  expect(host.setVisible).toHaveBeenCalledWith("c1", false);
  expect(store.occurrences()).toEqual([]);
});

test("one operation at a time", async () => {
  await init();
  let release!: (value: unknown) => void;
  host.sync.mockImplementationOnce(() => new Promise((resolve) => (release = resolve)));
  const first = store.sync();
  expect(store.busy()).toBe("sync");
  const second = await store.sync();
  expect(second).toEqual({ ok: false, error: "unavailable" });
  release(ok({ outcomes: [{ calendar_id: "c1", error: "network" }] }));
  await first;
  expect(store.busy()).toBeNull();
  expect(store.syncFailures()).toEqual(["c1"]);
});

test("the accounts whose sign-in was refused load with the lists (T-779)", async () => {
  host.signInFailed.mockResolvedValue(ok(["a"]));
  await init();
  expect(store.signInFailed()).toEqual(["a"]);
  // A failed read of the marks keeps the last ones and does not fail the lists.
  host.signInFailed.mockResolvedValue(err("storage"));
  await refresh();
  expect(store.signInFailed()).toEqual(["a"]);
  expect(store.listState()).toBe("ready");
  host.signInFailed.mockResolvedValue(ok([]));
  await refresh();
  expect(store.signInFailed()).toEqual([]);
  dispose();
  expect(store.signInFailed()).toEqual([]);
});

test("a change refused for the sign-in reads the marks again, nothing is shown as saved", async () => {
  await init();
  await setRange(...range);
  const eventsBefore = host.events.mock.calls.length;
  host.create.mockResolvedValue(err("unauthorized"));
  host.signInFailed.mockResolvedValue(ok(["a"]));
  const result = await store.createEvent("c1", {
    summary: "x",
    description: "",
    location: "",
    start: "2026-10-07T09:00:00",
    end: "2026-10-07T10:00:00",
    all_day: false,
    tzid: "Europe/Berlin",
    rrule: null,
    reminders: [],
    url: null,
  });
  expect(result).toEqual({ ok: false, error: "unauthorized" });
  expect(store.signInFailed()).toEqual(["a"]);
  expect(host.events.mock.calls.length).toBe(eventsBefore);
});

test("a new CalDAV password is passed through and the lists are read back only once accepted", async () => {
  await init();
  host.signInFailed.mockResolvedValue(ok(["a"]));
  await refresh();
  const listReads = host.accounts.mock.calls.length;

  host.updatePassword.mockResolvedValueOnce(err("unauthorized"));
  expect(await store.updateCaldavPassword("a", "wrong")).toEqual({
    ok: false,
    error: "unauthorized",
  });
  expect(host.updatePassword).toHaveBeenLastCalledWith("a", "wrong");
  expect(store.signInFailed()).toEqual(["a"]);

  host.updatePassword.mockResolvedValueOnce(ok(account));
  host.signInFailed.mockResolvedValue(ok([]));
  expect(await store.updateCaldavPassword("a", "right")).toEqual({ ok: true, value: account });
  expect(host.updatePassword).toHaveBeenLastCalledWith("a", "right");
  expect(host.accounts.mock.calls.length).toBeGreaterThan(listReads);
  expect(store.signInFailed()).toEqual([]);
  expect(store.busy()).toBeNull();
});

test("opening a link reports whether native accepted it", async () => {
  host.open.mockResolvedValueOnce({ accepted: true, operation_id: null });
  expect(await store.openLink("https://meet.google.com/abc-defg-hij")).toBe(true);
  expect(host.open).toHaveBeenCalledWith("https://meet.google.com/abc-defg-hij");
  host.open.mockResolvedValueOnce({ accepted: false, operation_id: null });
  expect(await store.openLink("https://meet.google.com/abc-defg-hij")).toBe(false);
  host.open.mockRejectedValueOnce(new Error("no"));
  expect(await store.openLink("https://meet.google.com/abc-defg-hij")).toBe(false);
});

test("disposal stops listening and drops what was loaded", async () => {
  await init();
  await setRange(...range);
  dispose();
  expect(host.changed).toBeNull();
  expect(store.accounts()).toEqual([]);
  expect(store.eventState()).toBe("idle");
});

test("changes and deletes one occurrence by its recurrence id, then reads back", async () => {
  await init();
  await setRange(...range);
  host.updateOccurrence.mockResolvedValue(ok({ calendar_id: "c1", uid: "a" }));
  host.deleteOccurrence.mockResolvedValue(ok(null));
  const draft = {
    summary: "x",
    description: "",
    location: "",
    start: "2026-10-14T09:00:00",
    end: "2026-10-14T10:00:00",
    all_day: false,
    tzid: "Europe/Berlin",
    rrule: null,
    reminders: [],
    url: null,
  };
  const before = host.events.mock.calls.length;
  expect((await store.updateOccurrence("c1", "a", "2026-10-14T09:00:00", draft)).ok).toBe(true);
  expect(host.updateOccurrence).toHaveBeenCalledWith("c1", "a", "2026-10-14T09:00:00", draft);
  expect((await store.deleteOccurrence("c1", "a", "2026-10-14T09:00:00")).ok).toBe(true);
  expect(host.deleteOccurrence).toHaveBeenCalledWith("c1", "a", "2026-10-14T09:00:00");
  expect(host.events.mock.calls.length).toBe(before + 2);
  host.deleteOccurrence.mockResolvedValue(err("not_found"));
  expect(await store.deleteOccurrence("c1", "a", "2026-10-21T09:00:00")).toEqual({
    ok: false,
    error: "not_found",
  });
});

test("a clicked reminder's event is taken when Calendar starts", async () => {
  host.takeOpen.mockResolvedValueOnce(
    ok({ calendar_id: "work", uid: "u1", at: "2026-01-12T08:00:00Z" }),
  );
  await init();
  await vi.waitFor(() =>
    expect(eventOpen.pending()).toEqual({
      calendarId: "work",
      uid: "u1",
      at: "2026-01-12T08:00:00Z",
    }),
  );
});

test("a reminder clicked while Calendar shows is taken once", async () => {
  await init();
  host.takeOpen.mockResolvedValueOnce(
    ok({ calendar_id: "work", uid: "u1", at: "2026-01-12T08:00:00Z" }),
  );
  host.openRequested!();
  await vi.waitFor(() =>
    expect(eventOpen.pending()).toEqual({
      calendarId: "work",
      uid: "u1",
      at: "2026-01-12T08:00:00Z",
    }),
  );
  expect(host.takeOpen).toHaveBeenCalledTimes(2);
  dispose();
  expect(host.openRequested).toBeNull();
});

test("release keeps data, view and anchor within 15 minutes and disposes after 15 minutes", async () => {
  vi.useFakeTimers();
  try {
    await init();
    await setRange(...range);
    const chosen = new Date("2026-06-15T00:00:00Z");
    store.setView("month");
    store.setAnchor(chosen);

    store.release();
    vi.advanceTimersByTime(10 * 60 * 1000);
    await init();
    expect(store.accounts().length).toBeGreaterThan(0);
    expect(store.occurrences().length).toBeGreaterThan(0);
    expect(store.listState()).toBe("ready");
    expect(store.eventState()).toBe("ready");
    expect(store.view()).toBe("month");
    expect(store.anchor().getTime()).toBe(chosen.getTime());

    store.release();
    vi.advanceTimersByTime(15 * 60 * 1000);
    expect(store.accounts()).toEqual([]);
    expect(store.eventState()).toBe("idle");
    expect(store.view()).toBe("month");
    expect(store.anchor().getTime()).toBe(chosen.getTime());
  } finally {
    dispose();
    vi.useRealTimers();
  }
});
