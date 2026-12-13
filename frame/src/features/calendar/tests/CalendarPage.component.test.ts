import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { cleanup, render } from "vitest-browser-svelte";
import "$styles/global.css";
import type {
  CalendarAccountV1,
  CalendarError,
  CalendarEventDraftV1,
  CalendarOccurrenceV1,
  CalendarV1,
} from "$shared/ipc/bindings";
import { emitNativeEvent } from "$shared/testing/native-events";
import {
  calendar,
  dayKey,
  eventOpen,
  linkOf,
  newEvent,
  parseEventUrl,
  startOfDay,
} from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";

type Server = {
  accounts: CalendarAccountV1[];
  calendars: CalendarV1[];
  events: CalendarOccurrenceV1[];
  next: number;
  fail: CalendarError | null;
  discoverFails: boolean;
};

const native = vi.hoisted(() => ({
  server: null as unknown as Server,
  create: vi.fn(),
  update: vi.fn(),
  updateOccurrence: vi.fn(),
  removeOccurrence: vi.fn(),
  remove: vi.fn(),
  addAccount: vi.fn(),
  open: vi.fn(),
  createTask: vi.fn(),
  findTask: vi.fn(),
  signIn: vi.fn(),
  addOauth: vi.fn(),
  discard: vi.fn(),
  cancel: vi.fn(),
  takeOpen: vi.fn(),
  search: vi.fn(),
  setDisplay: vi.fn(),
  importIcs: vi.fn(),
  exportIcs: vi.fn(),
  importDropped: vi.fn(),
}));

const ok = <T>(data: T) => ({ status: "ok" as const, data });
const err = (error: CalendarError) => ({ status: "error" as const, error });

// These tests drive the full editor; quick add (T-719) has its own test.
vi.mock("$domain/preferences", async (importOriginal) => {
  const real = await importOriginal<typeof import("$domain/preferences")>();
  const value: typeof real.preferences.value = (key) =>
    key === "calendar.quick_create" ? "false" : real.preferences.value(key);
  return { ...real, preferences: { ...real.preferences, value } };
});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(native.server.accounts),
    calendarCalendars: async () => ok(native.server.calendars),
    calendarEvents: async () => ok({ occurrences: [...native.server.events], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarDiscover: async () =>
      native.server.discoverFails
        ? err("not_found")
        : ok({ server_url: "https://cal.example.com/dav", username: "me@example.com" }),
    calendarAddAccount: native.addAccount,
    calendarCreateEvent: native.create,
    calendarUpdateEvent: native.update,
    calendarUpdateOccurrence: native.updateOccurrence,
    calendarDeleteOccurrence: native.removeOccurrence,
    calendarDeleteEvent: native.remove,
    browserOpenMeetingUrl: native.open,
    oauthSignIn: native.signIn,
    calendarAddOauthAccount: native.addOauth,
    oauthDiscardGrant: native.discard,
    oauthCancelSignIn: native.cancel,
    calendarTakeOpenRequest: native.takeOpen,
    calendarSearch: native.search,
    calendarSetDisplay: native.setDisplay,
    calendarImportIcs: native.importIcs,
    calendarExportIcs: native.exportIcs,
    calendarImportDropped: native.importDropped,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

vi.mock("$domain/resources", () => ({
  taskSession: () => ({ create: native.createTask }),
  findLinkedTask: native.findTask,
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000701", name: "Alex", kind: "default" }) },
}));

const today = startOfDay(new Date());
const at = (time: string) => `${dayKey(today)}T${time}`;

const occurrence = (patch: Partial<CalendarOccurrenceV1>): CalendarOccurrenceV1 => ({
  calendar_id: "work",
  uid: "uid",
  recurrence_id: null,
  summary: "",
  description: "",
  location: "",
  start: at("10:00:00"),
  end: at("11:00:00"),
  all_day: false,
  tzid: null,
  color: "#3366ff",
  status: "confirmed",
  recurring: false,
  read_only: false,
  url: null,
  organizer: null,
  attendees: [],
  reminders: [],
  ...patch,
});

function freshServer(): Server {
  return {
    accounts: [
      {
        id: "acc",
        kind: "caldav",
        name: "Work",
        server_url: "https://cal.example.com",
        username: "me",
      },
      {
        id: "feed",
        kind: "subscription",
        name: "Holidays",
        server_url: "https://h.example.com/h.ics",
        username: null,
      },
    ],
    calendars: [
      {
        id: "work",
        account_id: "acc",
        url: "u1",
        name: "Work",
        color: "#3366ff",
        read_only: false,
        visible: true,
      },
      {
        id: "holidays",
        account_id: "feed",
        url: "u2",
        name: "Holidays",
        color: "#cc3333",
        read_only: true,
        visible: true,
      },
    ],
    events: [
      occurrence({ uid: "standup", summary: "Standup" }),
      occurrence({
        uid: "holiday",
        calendar_id: "holidays",
        summary: "Founders Day",
        color: "#cc3333",
        all_day: true,
        start: dayKey(today),
        end: dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1)),
        read_only: true,
      }),
      occurrence({
        uid: "series",
        summary: "Weekly sync",
        start: at("14:00:00"),
        end: at("15:00:00"),
        recurring: true,
        recurrence_id: at("14:00:00"),
        series_start: `${dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() - 14))}T14:00:00`,
        series_end: `${dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() - 14))}T15:00:00`,
        series_tzid: null,
        rrule: "FREQ=WEEKLY",
        recurrence: { freq: "weekly", interval: 1, by_day: [] },
      }),
      occurrence({
        uid: "quarterly",
        summary: "Quarterly review",
        start: at("12:00:00"),
        end: at("12:30:00"),
        recurring: true,
        recurrence_id: at("12:00:00"),
        series_start: at("12:00:00"),
        series_end: at("12:30:00"),
        rrule: "FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU",
        recurrence: { freq: "monthly", interval: 1, custom: true },
      }),
      occurrence({
        uid: "offsite",
        summary: "Offsite",
        all_day: true,
        start: dayKey(today),
        end: dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1)),
      }),
      occurrence({
        uid: "call",
        summary: "Customer call",
        start: at("16:00:00"),
        end: at("17:00:00"),
        location: "https://us02web.zoom.us/j/123456789?pwd=abc",
      }),
    ],
    next: 1,
    fail: null,
    discoverFails: false,
  };
}

beforeEach(() => {
  native.server = freshServer();
  native.create.mockImplementation(async (calendarId: string, draft: CalendarEventDraftV1) => {
    if (native.server.fail) return err(native.server.fail);
    const uid = `new-${native.server.next++}`;
    native.server.events.push(
      occurrence({
        uid,
        calendar_id: calendarId,
        summary: draft.summary,
        start: draft.start,
        end: draft.end,
        all_day: draft.all_day,
      }),
    );
    return ok({ calendar_id: calendarId, uid });
  });
  native.update.mockImplementation(
    async (calendarId: string, uid: string, draft: CalendarEventDraftV1) => {
      if (native.server.fail) return err(native.server.fail);
      native.server.events = native.server.events.map((entry) =>
        entry.uid === uid
          ? { ...entry, summary: draft.summary, start: draft.start, end: draft.end }
          : entry,
      );
      return ok({ calendar_id: calendarId, uid });
    },
  );
  native.remove.mockImplementation(async (_calendar: string, uid: string) => {
    native.server.events = native.server.events.filter((entry) => entry.uid !== uid);
    return ok(null);
  });
  native.updateOccurrence.mockImplementation(async (calendarId: string, uid: string) =>
    ok({ calendar_id: calendarId, uid }),
  );
  native.removeOccurrence.mockResolvedValue(ok(null));
  native.createTask.mockResolvedValue("task-1");
  native.findTask.mockResolvedValue({ ok: true, id: null });
  native.takeOpen.mockResolvedValue(ok(null));
  native.signIn.mockResolvedValue(
    ok({
      handle: "grant-1",
      provider: "google",
      client_id: "id",
      tenant: null,
      expires_in_secs: 600,
      account_email: "me@gmail.com",
    }),
  );
  native.addOauth.mockImplementation(async () => {
    const account: CalendarAccountV1 = {
      id: "oauth",
      kind: "google",
      name: "Gmail",
      server_url: "https://www.googleapis.com",
      username: null,
    };
    native.server.accounts.push(account);
    return ok(account);
  });
  native.discard.mockResolvedValue(ok(null));
  native.cancel.mockResolvedValue(ok(null));
  native.addAccount.mockImplementation(async () => err("unauthorized"));
  native.open.mockResolvedValue({ accepted: true, operation_id: null });
});

afterEach(() => {
  // Unmount first: vitest-browser-svelte only unmounts in the next test's
  // beforeEach, and a page still mounted here answers the view reset below by
  // loading this test's events into the store after dispose(); the next test
  // then asks for the same range and is shown those leftover events.
  cleanup();
  eventOpen.clear();
  newEvent.clear();
  calendar.setView("week");
  calendar.setAnchor(startOfDay(new Date()));
  calendar.dispose();
  vi.clearAllMocks();
});

async function setup() {
  await page.viewport(1400, 900);
  const screen = await render(CalendarPage);
  screen.container.style.cssText = "inline-size:1380px;block-size:860px";
  return screen;
}

const eventButton = (screen: Awaited<ReturnType<typeof setup>>, name: RegExp) =>
  screen.getByRole("button", { name }).first();

test("switches between day, week, month and agenda, by button and by key", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();

  await screen.getByRole("radio", { name: "Month" }).click();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  expect(screen.container.querySelector(".weeks")).not.toBeNull();

  await screen.getByRole("radio", { name: "Agenda" }).click();
  await expect.element(screen.getByRole("heading", { level: 3 }).first()).toBeVisible();
  expect(screen.container.querySelector(".agenda")).not.toBeNull();

  await page.getByRole("radio", { name: "Day", exact: true }).click();
  expect(screen.container.querySelectorAll(".column")).toHaveLength(1);

  // Keys act on the page, not inside a form.
  document.body.focus();
  await userEvent.keyboard("w");
  await vi.waitFor(() => expect(screen.container.querySelectorAll(".column")).toHaveLength(7));
  await userEvent.keyboard("m");
  await vi.waitFor(() => expect(screen.container.querySelector(".weeks")).not.toBeNull());
  await userEvent.keyboard("t");
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
});

test("two resources with the same UID and start are both listed in day, week and agenda", async () => {
  native.server.events.push(
    occurrence({ uid: "twin", summary: "Twin one", start: at("16:00:00"), end: at("17:00:00") }),
    occurrence({ uid: "twin", summary: "Twin two", start: at("16:00:00"), end: at("17:00:00") }),
  );
  const screen = await setup();
  for (const view of ["Day", "Week", "Agenda"]) {
    await screen.getByRole("radio", { name: view, exact: true }).click();
    await expect.element(eventButton(screen, /Twin one/u)).toBeVisible();
    await expect.element(eventButton(screen, /Twin two/u)).toBeVisible();
  }
});

test("two all-day resources with the same UID are both listed in the month", async () => {
  const tomorrow = dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1));
  const after = dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 2));
  native.server.events.push(
    occurrence({ uid: "twin", summary: "Twin one", all_day: true, start: tomorrow, end: after }),
    occurrence({ uid: "twin", summary: "Twin two", all_day: true, start: tomorrow, end: after }),
  );
  const screen = await setup();
  await screen.getByRole("radio", { name: "Month" }).click();
  await expect.element(eventButton(screen, /Twin one/u)).toBeVisible();
  await expect.element(eventButton(screen, /Twin two/u)).toBeVisible();
});

test("the Today button and arrows move the view", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  await screen.getByRole("button", { name: "Next" }).last().click();
  await expect.element(eventButton(screen, /Standup/u)).not.toBeInTheDocument();
  await screen.getByRole("button", { name: "Today" }).click();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
});

test("a new event is created in the first writable calendar and shown only once saved", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  await screen.getByRole("button", { name: "New event" }).first().click();
  await expect.element(screen.getByRole("form", { name: "New event" })).toBeVisible();

  await screen.getByLabelText("Title").fill("Planning");
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.create).toHaveBeenCalledTimes(1));
  const [calendarId, draft] = native.create.mock.calls[0] as [string, CalendarEventDraftV1];
  expect(calendarId).toBe("work");
  expect(draft).toMatchObject({ summary: "Planning", all_day: false, rrule: null, reminders: [] });
  expect(draft.tzid).toBeTruthy();
  await expect.element(eventButton(screen, /Planning/u)).toBeVisible();
  await expect.element(screen.getByRole("form", { name: "New event" })).not.toBeInTheDocument();
});

test("pressing an empty slot opens a new event at that time", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  const column = screen.container.querySelector<HTMLElement>(".column[data-today]")!;
  // 394 px into a 48 px-per-hour column is 08:12, snapped to 08:15.
  await page.elementLocator(column).click({ position: { x: 20, y: 394 } });
  await expect.element(screen.getByRole("form", { name: "New event" })).toBeVisible();
  await expect.element(screen.getByLabelText("Start time")).toHaveValue("08:15");
  await expect.element(screen.getByLabelText("End time")).toHaveValue("09:15");
});

test("an event is edited and the list follows what native saved", async () => {
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await expect.element(screen.getByRole("heading", { name: "Standup" })).toBeVisible();
  await screen.getByRole("button", { name: "Edit" }).click();

  const title = screen.getByLabelText("Title");
  await expect.element(title).toHaveValue("Standup");
  await title.fill("Daily standup");
  await screen.getByLabelText("End time").fill("11:30");
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const [calendarId, uid, draft] = native.update.mock.calls[0] as [
    string,
    string,
    CalendarEventDraftV1,
  ];
  expect([calendarId, uid, draft.summary]).toEqual(["work", "standup", "Daily standup"]);
  expect(draft.end.endsWith("T11:30:00")).toBe(true);
  await expect.element(eventButton(screen, /Daily standup/u)).toBeVisible();
});

test("a refused save stays in the editor with its reason and shows nothing as saved", async () => {
  native.server.fail = "conflict";
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByLabelText("Title").fill("Changed");
  await screen.getByRole("button", { name: "Save" }).click();

  await expect
    .element(screen.getByRole("alert"))
    .toHaveTextContent(/Someone else changed this event/u);
  await expect.element(screen.getByRole("form", { name: "Edit event" })).toBeVisible();
  expect(native.server.events.find((entry) => entry.uid === "standup")?.summary).toBe("Standup");
});

test("rejects an end before the start without calling native", async () => {
  const screen = await setup();
  await screen.getByRole("button", { name: "New event" }).first().click();
  // The end is set after the start: a moved start takes the end along (T-737).
  await screen.getByLabelText("Start time").fill("09:00");
  await screen.getByLabelText("End time").fill("00:00");
  await screen.getByRole("button", { name: "Save" }).click();
  await expect.element(screen.getByText("The end must not be before the start.")).toBeVisible();
  expect(native.create).not.toHaveBeenCalled();
});

test("deleting asks first, then removes the event", async () => {
  const screen = await setup();
  await eventButton(screen, /Customer call/u).click();
  await screen.getByRole("button", { name: "Delete" }).click();
  await expect.element(screen.getByText("Delete this event?")).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: "Delete" }).click();
  await vi.waitFor(() => expect(native.remove).toHaveBeenCalledWith("work", "call"));
  await expect.element(eventButton(screen, /Customer call/u)).not.toBeInTheDocument();
});

test("read-only calendars show no edit controls", async () => {
  const screen = await setup();
  await eventButton(screen, /Founders Day/u).click();
  await expect.element(screen.getByRole("heading", { name: "Founders Day" })).toBeVisible();
  await expect.element(screen.getByText("This calendar is read-only.")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Edit" })).not.toBeInTheDocument();
  await expect.element(screen.getByRole("button", { name: "Delete" })).not.toBeInTheDocument();
});

test("editing a repeating event asks which events, then writes only that scope", async () => {
  const screen = await setup();
  await eventButton(screen, /Weekly sync/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await expect.element(screen.getByText("Edit which events?")).toBeVisible();
  expect(native.update).not.toHaveBeenCalled();

  await screen.getByRole("button", { name: "This event" }).click();
  await expect.element(screen.getByText("Changes apply to this event only.")).toBeVisible();
  await expect.element(screen.getByLabelText("Every")).not.toBeInTheDocument();
  await screen.getByLabelText("Title").fill("Weekly sync (moved room)");
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.updateOccurrence).toHaveBeenCalledTimes(1));
  const [calendarId, uid, instance, draft] = native.updateOccurrence.mock.calls[0] as [
    string,
    string,
    string,
    CalendarEventDraftV1,
  ];
  expect([calendarId, uid, instance, draft.summary]).toEqual([
    "work",
    "series",
    at("14:00:00"),
    "Weekly sync (moved room)",
  ]);
  expect(native.update).not.toHaveBeenCalled();
});

test("editing all events sends the series start and the structured rule", async () => {
  const screen = await setup();
  await eventButton(screen, /Weekly sync/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "All events" }).click();
  await expect.element(screen.getByText("Changes apply to all occurrences.")).toBeVisible();

  const every = screen.getByLabelText("Every");
  await expect.element(every).toHaveValue(1);
  await every.fill("2");
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const [calendarId, uid, draft] = native.update.mock.calls[0] as [
    string,
    string,
    CalendarEventDraftV1,
  ];
  const first = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 14);
  expect([calendarId, uid]).toEqual(["work", "series"]);
  expect(draft.start).toContain(dayKey(first));
  expect(draft.recurrence).toMatchObject({ freq: "weekly", interval: 2 });
  expect(native.updateOccurrence).not.toHaveBeenCalled();
});

test("a rule the form cannot express is shown read-only and sent back untouched", async () => {
  const screen = await setup();
  await eventButton(screen, /Quarterly review/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "All events" }).click();
  await expect.element(screen.getByText(/more complex than the form can show/u)).toBeVisible();
  await expect.element(screen.getByText("FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU")).toBeVisible();
  await expect.element(screen.getByLabelText("Every")).not.toBeInTheDocument();
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const draft = native.update.mock.calls[0]![2] as CalendarEventDraftV1;
  expect(draft.rrule).toBe("FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU");
  expect(draft.recurrence ?? null).toBeNull();
});

test("deleting a repeating event asks which events and deletes that scope", async () => {
  const screen = await setup();
  await eventButton(screen, /Weekly sync/u).click();
  await screen.getByRole("button", { name: "Delete" }).click();
  await expect.element(screen.getByText("Delete which events?")).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: "This event" }).click();
  await vi.waitFor(() =>
    expect(native.removeOccurrence).toHaveBeenCalledWith("work", "series", at("14:00:00")),
  );
  expect(native.remove).not.toHaveBeenCalled();

  await eventButton(screen, /Quarterly review/u).click();
  await screen.getByRole("button", { name: "Delete" }).click();
  await screen.getByRole("button", { name: "All events" }).click();
  await vi.waitFor(() => expect(native.remove).toHaveBeenCalledWith("work", "quarterly"));
});

const neighbour = (screen: Awaited<ReturnType<typeof setup>>, selector: string) => {
  const columns = [...screen.container.querySelectorAll<HTMLElement>(selector)];
  const index = columns.findIndex((column) => column.dataset.day === dayKey(today));
  const target = columns[index < columns.length - 1 ? index + 1 : index - 1]!;
  return { target, key: target.dataset.day! };
};

test("dragging an all-day banner moves it to another day", async () => {
  const screen = await setup();
  const chip = eventButton(screen, /Offsite/u);
  await expect.element(chip).toBeVisible();
  const { target, key } = neighbour(screen, ".banner-column");
  await userEvent.dragAndDrop(chip, page.elementLocator(target));

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const [, uid, draft] = native.update.mock.calls[0] as [string, string, CalendarEventDraftV1];
  expect(uid).toBe("offsite");
  expect(draft).toMatchObject({ all_day: true, start: key });
});

test("dragging a timed event to another day column moves it there", async () => {
  const screen = await setup();
  const block = eventButton(screen, /Customer call/u);
  await expect.element(block).toBeVisible();
  const { target, key } = neighbour(screen, ".column");
  await userEvent.dragAndDrop(block, page.elementLocator(target));

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const [, uid, draft] = native.update.mock.calls[0] as [string, string, CalendarEventDraftV1];
  expect(uid).toBe("call");
  expect(draft.start.startsWith(key)).toBe(true);
});

test("moving a repeating event asks which events first", async () => {
  const screen = await setup();
  const block = eventButton(screen, /Weekly sync/u);
  await expect.element(block).toBeVisible();
  const { target } = neighbour(screen, ".column");
  await userEvent.dragAndDrop(block, page.elementLocator(target));
  await expect.element(screen.getByText("Move which events?")).toBeVisible();
  expect(native.update).not.toHaveBeenCalled();
  expect(native.updateOccurrence).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: "All events" }).click();
  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  expect(native.update.mock.calls[0]![1]).toBe("series");
});

test("a meeting link goes to native meeting routing", async () => {
  const screen = await setup();
  await eventButton(screen, /Customer call/u).click();
  await screen.getByRole("button", { name: "Join" }).click();
  expect(native.open).toHaveBeenCalledWith("https://us02web.zoom.us/j/123456789?pwd=abc");
});

test("hidden calendars come from native, and a change event reloads them", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  native.server.events = native.server.events.filter((entry) => entry.uid !== "standup");
  emitNativeEvent("calendarChanged", { version: 1 });
  await expect.element(eventButton(screen, /Standup/u)).not.toBeInTheDocument();
});

test("the password is never shown back and is cleared when submitted", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  const screen = await setup();
  await screen.getByRole("button", { name: "Accounts" }).first().click();
  await screen.getByRole("button", { name: "Add CalDAV account" }).click();
  await screen.getByLabelText("Email address or server address").fill("me@example.com");
  await screen.getByRole("button", { name: "Continue" }).click();

  const password = screen.getByLabelText("Password", { exact: true });
  await expect
    .element(screen.getByLabelText("Server address"))
    .toHaveValue("https://cal.example.com/dav");
  await expect.element(password).toHaveAttribute("type", "password");
  await password.fill("s3cret");
  await screen.getByRole("button", { name: "Sign in" }).click();

  await vi.waitFor(() => expect(native.addAccount).toHaveBeenCalledTimes(1));
  expect(native.addAccount).toHaveBeenCalledWith(
    "https://cal.example.com/dav",
    "me@example.com",
    "s3cret",
    null,
  );
  await expect
    .element(screen.getByRole("alert"))
    .toHaveTextContent(/rejected the user name or password/u);
  await expect.element(password).toHaveValue("");
  expect(document.body.innerHTML).not.toContain("s3cret");
});

test("shows a way to add calendars when there are none", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  native.server.events = [];
  const screen = await setup();
  await expect.element(screen.getByRole("heading", { name: "No calendars yet" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "New event" }).first()).toBeDisabled();
});

test("an event becomes a task due when it starts, with a link back to the event", async () => {
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Create task" }).click();

  await expect.element(screen.getByText("Task created")).toBeVisible();
  expect(native.createTask).toHaveBeenCalledTimes(1);
  const input = native.createTask.mock.calls[0]![0] as {
    title: string;
    dueDate: string;
    dueTime: string;
    context: { url: string; title: string };
  };
  expect([input.title, input.dueDate, input.dueTime]).toEqual(["Standup", dayKey(today), "10:00"]);
  expect(parseEventUrl(input.context.url)).toEqual({
    calendarId: "work",
    uid: "standup",
    at: at("10:00:00"),
  });
  // Once made, it is not made again from the same details.
  await expect.element(screen.getByRole("button", { name: "Create task" })).toBeDisabled();
});

test("a task that could not be made says so and can be tried again", async () => {
  native.createTask.mockResolvedValueOnce(null);
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Create task" }).click();
  await expect.element(screen.getByText("The task could not be created.")).toBeVisible();
  await screen.getByRole("button", { name: "Create task" }).click();
  await expect.element(screen.getByText("Task created")).toBeVisible();
  expect(native.createTask).toHaveBeenCalledTimes(2);
});

test("an event that already has a task is not made into a second one", async () => {
  native.findTask.mockResolvedValueOnce({ ok: true, id: "task-0" });
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Create task" }).click();

  await expect.element(screen.getByText("Already a task")).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Create task" })).toBeDisabled();
  expect(native.createTask).not.toHaveBeenCalled();
  expect(native.findTask).toHaveBeenCalledTimes(1);
  const [profileId, url, title] = native.findTask.mock.calls[0] as [string, string, string];
  expect(profileId).toBe("00000000000000000000000701");
  expect(parseEventUrl(url)).toEqual({
    calendarId: "work",
    uid: "standup",
    at: at("10:00:00"),
  });
  expect(title).toBe("Standup");
});

test("a failed lookup makes no task and can be tried again", async () => {
  native.findTask.mockResolvedValueOnce({ ok: false });
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Create task" }).click();
  await expect.element(screen.getByText("The task could not be created.")).toBeVisible();
  expect(native.createTask).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: "Create task" }).click();
  await expect.element(screen.getByText("Task created")).toBeVisible();
  expect(native.createTask).toHaveBeenCalledTimes(1);
});

test("opens on the event another surface asked for, on its own day", async () => {
  const later = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 21);
  const start = `${dayKey(later)}T15:00:00`;
  native.server.events = [
    occurrence({
      uid: "far",
      summary: "Offsite dinner",
      start,
      end: `${dayKey(later)}T17:00:00`,
    }),
  ];
  eventOpen.open(linkOf(native.server.events[0]!));
  const screen = await setup();
  await expect.element(screen.getByRole("heading", { name: "Offsite dinner" })).toBeVisible();
  expect(eventOpen.pending()).toBeNull();
});

test("opens on the event a clicked reminder named", async () => {
  const later = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 21);
  const start = `${dayKey(later)}T15:00:00`;
  native.server.events = [
    occurrence({
      uid: "far",
      summary: "Offsite dinner",
      start,
      end: `${dayKey(later)}T17:00:00`,
    }),
  ];
  native.takeOpen.mockResolvedValueOnce(ok({ calendar_id: "work", uid: "far", at: start }));
  const screen = await setup();
  await expect.element(screen.getByRole("heading", { name: "Offsite dinner" })).toBeVisible();
  expect(eventOpen.pending()).toBeNull();
});

async function openAccounts(screen: Awaited<ReturnType<typeof setup>>) {
  await screen.getByRole("button", { name: "Accounts" }).first().click();
}

// Calendar's "Add Google or Microsoft account" is the one shared account form. It
// starts on Google and also offers the mailbox; these tests follow the calendar
// half, so the mailbox switch goes off.
async function openProviderForm(screen: Awaited<ReturnType<typeof setup>>) {
  await openAccounts(screen);
  await screen.getByRole("button", { name: "Add Google or Microsoft account" }).click();
  await screen.getByRole("switch", { name: "Also add my mail" }).click();
}

test("signs in with Google, clears the secret on submit and adds the account", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  const screen = await setup();
  await openProviderForm(screen);
  await expect.element(screen.getByText(/docs\/fork-oauth\.md/u)).toBeVisible();

  await screen.getByLabelText("Client ID").fill("client-123");
  const secret = screen.getByLabelText("Client secret (optional)");
  await expect.element(secret).toHaveAttribute("type", "password");
  await secret.fill("shh-secret");
  await screen.getByLabelText("Display name").fill("Gmail");
  await screen.getByRole("button", { name: "Sign in with Google" }).last().click();

  expect(native.signIn).toHaveBeenCalledWith("google", "client-123", null, "shh-secret", [
    "calendar",
  ]);
  await vi.waitFor(() => expect(native.addOauth).toHaveBeenCalledTimes(1));
  expect(native.addOauth).toHaveBeenCalledWith("grant-1", "Gmail");
  expect(document.body.innerHTML).not.toContain("shh-secret");
  // The panel closes and returns to the calendar grid.
  await vi.waitFor(() => expect(screen.container.querySelector(".panel")).toBeNull());
  expect(native.discard).not.toHaveBeenCalled();
});

test("a refused account keeps the form with its reason, secret cleared", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  native.addOauth.mockResolvedValue(err("unauthorized"));
  const screen = await setup();
  await openProviderForm(screen);
  await screen.getByLabelText("Client ID").fill("client-123");
  const secret = screen.getByLabelText("Client secret (optional)");
  await secret.fill("shh-secret");
  await screen.getByRole("button", { name: "Sign in with Google" }).last().click();

  await expect.element(screen.getByText(/The calendar could not be added/u)).toBeVisible();
  await expect.element(secret).toHaveValue("");
  await expect.element(screen.getByText(/cleared after it was sent/u)).toBeVisible();
});

test("Microsoft asks for a tenant, warns about single occurrences, and a cancelled sign-in says nothing", async () => {
  native.server.accounts = [];
  native.server.calendars = [];
  let release!: (value: unknown) => void;
  native.signIn.mockImplementationOnce(() => new Promise((resolve) => (release = resolve)));
  const screen = await setup();
  await openProviderForm(screen);
  await screen.getByRole("button", { name: "Microsoft 365 / Outlook" }).click();
  await expect.element(screen.getByLabelText("Tenant (optional)")).toBeVisible();
  await expect.element(screen.getByLabelText("Client secret (optional)")).not.toBeInTheDocument();
  await expect.element(screen.getByText(/one reminder per event/u)).toBeVisible();

  await screen.getByLabelText("Client ID").fill("ms-client");
  await screen.getByLabelText("Tenant (optional)").fill("organizations");
  await screen.getByRole("button", { name: "Sign in with Microsoft" }).last().click();
  await expect.element(screen.getByText("Waiting for the browser…")).toBeVisible();
  await screen.getByRole("button", { name: "Cancel sign-in" }).click();
  expect(native.cancel).toHaveBeenCalledTimes(1);
  release(err("cancelled" as never));

  expect(native.signIn).toHaveBeenCalledWith("microsoft", "ms-client", "organizations", null, [
    "calendar",
  ]);
  await expect.element(screen.getByLabelText("Client ID")).toBeVisible();
  await expect.element(screen.getByRole("alert")).not.toBeInTheDocument();
  expect(native.addOauth).not.toHaveBeenCalled();
});

test("today highlight in MiniMonth, MonthGrid and AgendaList updates after midnight", async () => {
  const before = new Date(today.getFullYear(), today.getMonth(), today.getDate(), 23, 59, 30);
  const tomorrow = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1, 0, 0, 30);
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
  vi.setSystemTime(before);
  try {
    native.server.events = [
      occurrence({
        uid: "today-ev",
        summary: "Today event",
        start: at("10:00:00"),
        end: at("11:00:00"),
      }),
      occurrence({
        uid: "tomorrow-ev",
        summary: "Tomorrow event",
        start: `${dayKey(tomorrow)}T10:00:00`,
        end: `${dayKey(tomorrow)}T11:00:00`,
      }),
    ];
    const screen = await setup();
    await expect.element(screen.getByText("Today event")).toBeVisible();

    const miniCurrent = () =>
      screen.container.querySelector('.mini .day[aria-current="date"]')?.textContent?.trim();
    expect(miniCurrent()).toBe(String(today.getDate()));

    await screen.getByRole("radio", { name: "Month" }).click();
    const monthToday = () =>
      screen.container.querySelector(".month .cell[data-today] .number")?.textContent?.trim();
    expect(monthToday()).toBe(String(today.getDate()));

    vi.setSystemTime(tomorrow);
    await vi.advanceTimersByTimeAsync(60_000);
    await expect.poll(miniCurrent).toBe(String(tomorrow.getDate()));
    await expect.poll(monthToday).toBe(String(tomorrow.getDate()));

    await screen.getByRole("radio", { name: "Agenda" }).click();
    await expect
      .poll(() => screen.container.querySelector(".agenda .day[data-today]")?.textContent)
      .toContain("Tomorrow event");
  } finally {
    vi.useRealTimers();
  }
});

test("arrow keys inside the calendar sidebar do not step the main view", async () => {
  const screen = await setup();
  const heading = screen.container.querySelector(".toolbar h1")!;
  const before = heading.textContent;

  const miniDay = screen.container.querySelector<HTMLButtonElement>(".mini .day")!;
  miniDay.focus();
  await userEvent.keyboard("{ArrowLeft}{ArrowRight}{ArrowUp}{ArrowDown}");
  expect(heading.textContent).toBe(before);

  const calendarCheck = screen.container.querySelector<HTMLInputElement>(
    ".sidebar input[type='checkbox']",
  )!;
  calendarCheck.focus();
  await userEvent.keyboard("{ArrowLeft}{ArrowRight}");
  expect(heading.textContent).toBe(before);
});

test("opening a side panel moves focus into .panel and restores it on close", async () => {
  const screen = await setup();

  const newBtn = screen.getByRole("button", { name: "New event" });
  await newBtn.click();
  await vi.waitFor(() => {
    const panel = screen.container.querySelector(".panel");
    expect(panel && panel.contains(document.activeElement)).toBe(true);
  });
  await userEvent.keyboard("{Escape}");
  await expect.element(newBtn).toHaveFocus();

  const recurringBtn = eventButton(screen, /Weekly sync/u);
  await recurringBtn.click();
  await vi.waitFor(() => {
    const panel = screen.container.querySelector(".panel");
    expect(panel && panel.contains(document.activeElement)).toBe(true);
  });
  await screen.getByRole("button", { name: "Edit" }).click();
  await vi.waitFor(() => {
    const panel = screen.container.querySelector(".panel .scope");
    expect(panel && panel.contains(document.activeElement)).toBe(true);
  });
  await userEvent.keyboard("{Escape}");
  await expect.element(recurringBtn).toHaveFocus();
});

test("the editor shows the one-reminder hint for Microsoft calendars and omits it for CalDAV", async () => {
  native.server.accounts = [
    {
      id: "a-ms",
      kind: "microsoft",
      name: "Work 365",
      server_url: "https://graph.microsoft.com/v1.0",
      username: "me@contoso.com",
      oauth: { client_id: "ms-client", tenant: "common" },
    },
    {
      id: "a-dav",
      kind: "caldav",
      name: "Personal",
      server_url: "https://cal.example.com/dav",
      username: "me@example.com",
      oauth: null,
    },
  ];
  native.server.calendars = [
    {
      id: "c-ms",
      account_id: "a-ms",
      url: "https://graph.microsoft.com/v1.0/me/calendars/c-ms",
      name: "Work 365",
      color: "#2255aa",
      read_only: false,
      visible: true,
    },
    {
      id: "c-dav",
      account_id: "a-dav",
      url: "https://cal.example.com/dav/personal",
      name: "Personal",
      color: "#aa5522",
      read_only: false,
      visible: true,
    },
  ];
  const screen = await setup();

  await screen.getByRole("button", { name: "New event" }).click();
  await expect
    .element(screen.getByText("Microsoft calendars keep one reminder per event."))
    .toBeVisible();

  await screen.getByRole("button", { name: "Calendar", exact: true }).click();
  await screen.getByRole("option", { name: "Personal" }).click();
  await expect
    .element(screen.getByText("Microsoft calendars keep one reminder per event."))
    .not.toBeInTheDocument();
});

test("editing all events of a Microsoft series locks times and repeat rule", async () => {
  native.update.mockResolvedValue(ok({ calendar_id: "c-ms", uid: "s1" }));
  native.server.accounts = [
    {
      id: "a-ms",
      kind: "microsoft",
      name: "Work 365",
      server_url: "https://graph.microsoft.com/v1.0",
      username: "me@contoso.com",
      oauth: { client_id: "ms-client", tenant: "common" },
    },
  ];
  native.server.calendars = [
    {
      id: "c-ms",
      account_id: "a-ms",
      url: "https://graph.microsoft.com/v1.0/me/calendars/c-ms",
      name: "Work 365",
      color: "#2255aa",
      read_only: false,
      visible: true,
    },
  ];
  native.server.events = [
    occurrence({
      calendar_id: "c-ms",
      uid: "s1",
      summary: "Weekly Sync",
      recurring: true,
      recurrence_id: at("10:00:00"),
      series_start: null,
      series_end: null,
      rrule: null,
      recurrence: null,
    }),
  ];
  const screen = await setup();

  await screen.getByRole("button", { name: /Weekly Sync/u }).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "All events" }).click();

  await expect.element(screen.getByLabelText("All day")).toBeDisabled();
  await expect.element(screen.getByLabelText("Start date")).toBeDisabled();
  await expect.element(screen.getByLabelText("Start time")).toBeDisabled();
  await expect.element(screen.getByLabelText("End date")).toBeDisabled();
  await expect.element(screen.getByLabelText("End time")).toBeDisabled();
  await expect.element(screen.getByLabelText("Repeat")).not.toBeInTheDocument();
  await expect
    .element(screen.getByText("The times and repeat rule of this series cannot be changed here."))
    .toBeVisible();

  await screen.getByLabelText("Title").fill("Weekly Sync Updated");
  await screen.getByRole("button", { name: "Save" }).click();

  await vi.waitFor(() => expect(native.update).toHaveBeenCalledTimes(1));
  const [, , sentDraft] = native.update.mock.calls[0] as [string, string, CalendarEventDraftV1];
  expect(sentDraft.summary).toBe("Weekly Sync Updated");
  expect(sentDraft.rrule).toBeNull();
  expect(sentDraft.recurrence).toBeNull();
});

test("Escape while an input method composes keeps the side panel open; a plain Escape closes it", async () => {
  const screen = await setup();
  await screen.getByRole("button", { name: "New event" }).click();
  await vi.waitFor(() => expect(screen.container.querySelector(".panel")).not.toBeNull());
  const send = (init: KeyboardEventInit) =>
    document.activeElement!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true, ...init }),
    );
  send({ isComposing: true });
  send({ keyCode: 229 });
  expect(screen.container.querySelector(".panel")).not.toBeNull();
  send({});
  await vi.waitFor(() => expect(screen.container.querySelector(".panel")).toBeNull());
});

test("remounting CalendarPage restores view, anchor and events without a Loading state", async () => {
  const first = await setup();
  await first.getByRole("radio", { name: "Month" }).click();
  await first.getByRole("button", { name: "Next" }).last().click();
  const headingBefore = first.container.querySelector(".toolbar h1")!.textContent;
  expect(calendar.view()).toBe("month");

  await first.unmount();

  const second = await render(CalendarPage);
  await expect
    .element(second.container.querySelector<HTMLElement>(".toolbar h1")!)
    .toHaveTextContent(headingBefore!);
  expect(calendar.view()).toBe("month");
  expect(second.container.textContent).not.toContain("Loading");
});

test("a new event asked for by Mail opens the editor with its title and notes (T-713)", async () => {
  newEvent.open({ summary: "Budget review", description: "From Ann\n\nFriday?" });
  const screen = await setup();
  await expect.element(screen.getByLabelText("Title")).toHaveValue("Budget review");
  await expect.element(screen.getByLabelText("Notes")).toHaveValue("From Ann\n\nFriday?");
  expect(newEvent.pending()).toBeNull();
  // Nothing is saved until the person saves it.
  expect(native.create).not.toHaveBeenCalled();
});

test("search lists matching events and opens the chosen one on its day (T-717)", async () => {
  const later = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 40);
  const budget = occurrence({
    uid: "budget",
    summary: "Budget review",
    location: "Room 4",
    start: `${dayKey(later)}T15:00:00`,
    end: `${dayKey(later)}T16:00:00`,
  });
  native.server.events = [...native.server.events, budget];
  native.search.mockResolvedValue(ok({ occurrences: [budget], truncated: false }));
  const screen = await setup();
  const before = screen.container.querySelector<HTMLElement>(".toolbar")!.getBoundingClientRect();
  await screen.getByRole("searchbox", { name: "Search events" }).fill("budget");
  await vi.waitFor(() => expect(native.search).toHaveBeenLastCalledWith("budget"));
  const results = screen.getByRole("listbox", { name: "Matching events" });
  await expect.element(results.getByRole("option", { name: /Budget review/u })).toBeVisible();
  // The results hang over the page: the toolbar keeps its size.
  expect(screen.container.querySelector<HTMLElement>(".toolbar")!.getBoundingClientRect()).toEqual(
    before,
  );
  await results.getByRole("option", { name: /Budget review/u }).click();
  await expect.element(screen.getByRole("heading", { name: "Budget review" })).toBeVisible();
  await expect.element(results).not.toBeInTheDocument();
});

test("search says when nothing matches", async () => {
  native.search.mockResolvedValue(ok({ occurrences: [], truncated: false }));
  const screen = await setup();
  await screen.getByRole("searchbox", { name: "Search events" }).fill("nothing here");
  await expect.element(screen.getByText("No events match.")).toBeVisible();
});

test("the year view shows twelve months, marks busy days and opens a day (T-720)", async () => {
  const screen = await setup();
  await screen.getByRole("radio", { name: "Year" }).click();
  const year = screen.getByRole("region", { name: "Year" });
  await expect.element(year).toBeVisible();
  expect(year.element().querySelectorAll("section.month")).toHaveLength(12);
  const busyToday = year.getByRole("button", { name: /has events$/u }).first();
  await expect.element(busyToday).toHaveAttribute("aria-current", "date");
  await busyToday.click();
  await expect.element(screen.getByRole("radio", { name: "Day", exact: true })).toBeChecked();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
});

test("x shows the multi-day view of the set span and y the year (T-720)", async () => {
  const screen = await setup();
  document.body.focus();
  await userEvent.keyboard("x");
  await expect.element(screen.getByRole("radio", { name: "4 days" })).toBeChecked();
  await vi.waitFor(() => expect(screen.container.querySelectorAll(".column")).toHaveLength(4));
  await userEvent.keyboard("y");
  await expect.element(screen.getByRole("region", { name: "Year" })).toBeVisible();
});

test("go to date moves the view to the chosen day (T-720)", async () => {
  const screen = await setup();
  await screen.getByRole("radio", { name: "Day", exact: true }).click();
  document.body.focus();
  await userEvent.keyboard("g");
  const dialog = screen.getByRole("dialog", { name: "Go to date" });
  await expect.element(dialog).toBeVisible();
  // The own date field (T-738) reads a year-first date in every format.
  await dialog.getByLabelText("Date", { exact: true }).fill("2031-03-14");
  await dialog.getByRole("button", { name: "Go" }).click();
  await expect.element(dialog).not.toBeInTheDocument();
  // The title's full form is its name; a narrow toolbar may show a shorter one (T-761).
  await expect
    .element(screen.getByRole("heading", { level: 1 }))
    .toHaveAccessibleName(/14.*2031|2031.*14/u);
});

const personal: CalendarV1 = {
  id: "personal",
  account_id: "acc",
  url: "u3",
  name: "Personal",
  color: "#aa5522",
  read_only: false,
  visible: true,
};

test("Duplicate opens a new event with the same fields; Save adds a copy (T-723)", async () => {
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Duplicate" }).click();
  await expect.element(screen.getByRole("heading", { name: "New event" })).toBeVisible();
  await expect.element(screen.getByLabelText("Title")).toHaveValue("Standup");
  await screen.getByRole("button", { name: "Save" }).click();
  await vi.waitFor(() => expect(native.create).toHaveBeenCalledOnce());
  const [calendarId, draft] = native.create.mock.calls[0] as [string, CalendarEventDraftV1];
  expect(calendarId).toBe("work");
  expect(draft.summary).toBe("Standup");
  expect(native.update).not.toHaveBeenCalled();
});

test("a read-only event can be duplicated into a calendar that takes events (T-723)", async () => {
  const screen = await setup();
  await eventButton(screen, /Founders Day/u).click();
  await expect.element(screen.getByRole("button", { name: "Edit" })).not.toBeInTheDocument();
  await screen.getByRole("button", { name: "Duplicate" }).click();
  await screen.getByRole("button", { name: "Save" }).click();
  await vi.waitFor(() => expect(native.create).toHaveBeenCalledOnce());
  expect(native.create.mock.calls[0]![0]).toBe("work");
});

test("editing an event can move it to another calendar: copy first, then remove (T-723)", async () => {
  native.server.calendars = [...native.server.calendars, personal];
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "Calendar", exact: true }).click();
  await screen.getByRole("option", { name: "Personal" }).click();
  await screen.getByRole("button", { name: "Save" }).click();
  await vi.waitFor(() => expect(native.remove).toHaveBeenCalledWith("work", "standup"));
  expect(native.create.mock.calls[0]![0]).toBe("personal");
  expect(native.create.mock.invocationCallOrder[0]!).toBeLessThan(
    native.remove.mock.invocationCallOrder[0]!,
  );
  expect(native.update).not.toHaveBeenCalled();
});

test("a failed copy keeps the event where it was (T-723)", async () => {
  native.server.calendars = [...native.server.calendars, personal];
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "Calendar", exact: true }).click();
  await screen.getByRole("option", { name: "Personal" }).click();
  native.server.fail = "conflict";
  await screen.getByRole("button", { name: "Save" }).click();
  await expect.element(screen.getByRole("alert").first()).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
});

test("a repeating event keeps its calendar: no calendar choice when editing it (T-723)", async () => {
  native.server.calendars = [...native.server.calendars, personal];
  const screen = await setup();
  await eventButton(screen, /Weekly sync/u).click();
  await screen.getByRole("button", { name: "Edit" }).click();
  await screen.getByRole("button", { name: "All events" }).click();
  await expect.element(screen.getByLabelText("Title")).toHaveValue("Weekly sync");
  await expect
    .element(screen.getByRole("button", { name: "Calendar", exact: true }))
    .not.toBeInTheDocument();
});

test("n and p step the view, c starts a new event, ? lists the keys (T-730)", async () => {
  const screen = await setup();
  const heading = () => screen.container.querySelector(".toolbar h1")!.textContent;
  const start = heading();
  document.body.focus();
  await userEvent.keyboard("n");
  await vi.waitFor(() => expect(heading()).not.toBe(start));
  await userEvent.keyboard("p");
  await vi.waitFor(() => expect(heading()).toBe(start));
  await userEvent.keyboard("k");
  await vi.waitFor(() => expect(heading()).not.toBe(start));
  await userEvent.keyboard("j");
  await vi.waitFor(() => expect(heading()).toBe(start));

  await userEvent.keyboard("c");
  await expect.element(screen.getByRole("heading", { name: "New event" })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect.element(screen.getByRole("heading", { name: "New event" })).not.toBeInTheDocument();

  document.body.focus();
  await userEvent.keyboard("?");
  const keys = screen.getByRole("region", { name: "Keyboard shortcuts" });
  await expect.element(keys).toBeVisible();
  await expect.element(keys.getByText("Go to today")).toBeVisible();
  await userEvent.keyboard("?");
  await expect.element(keys).not.toBeInTheDocument();
});

test("typing in a field never triggers a shortcut (T-730)", async () => {
  native.search.mockResolvedValue(ok({ occurrences: [], truncated: false }));
  const screen = await setup();
  const heading = screen.container.querySelector(".toolbar h1")!.textContent;
  await screen.getByRole("searchbox", { name: "Search events" }).fill("");
  await userEvent.keyboard("ncp?");
  await expect
    .element(screen.getByRole("searchbox", { name: "Search events" }))
    .toHaveValue("ncp?");
  expect(screen.container.querySelector(".toolbar h1")!.textContent).toBe(heading);
  await expect.element(screen.getByRole("heading", { name: "New event" })).not.toBeInTheDocument();
});

test("Backspace on an open event asks before deleting it (T-730)", async () => {
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await expect.element(screen.getByRole("heading", { name: "Standup" })).toBeVisible();
  document.body.focus();
  await userEvent.keyboard("{Backspace}");
  await expect.element(screen.getByText("Delete this event?")).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: "Delete" }).click();
  await vi.waitFor(() => expect(native.remove).toHaveBeenCalledWith("work", "standup"));
});

test("Backspace on a repeating event asks which events (T-730)", async () => {
  const screen = await setup();
  await eventButton(screen, /Weekly sync/u).click();
  document.body.focus();
  await userEvent.keyboard("{Delete}");
  await expect.element(screen.getByRole("button", { name: "All events" })).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
});

test("a calendar gets its own name and colour from the sidebar (T-727)", async () => {
  native.setDisplay.mockImplementation(
    async (id: string, name: string | null, color: string | null) => {
      native.server.calendars = native.server.calendars.map((entry) =>
        entry.id === id ? { ...entry, name: name ?? "Work", color: color ?? "#3366ff" } : entry,
      );
      return ok(null);
    },
  );
  const screen = await setup();
  await screen.getByRole("button", { name: "Name and colour of Work" }).click();
  const look = screen.getByRole("region", { name: "Work" });
  await look.getByLabelText("Name", { exact: true }).fill("Office");
  await look.getByRole("button", { name: "Colour", exact: true }).click();
  await look.getByRole("button", { name: "Basil", exact: true }).click();
  await look.getByRole("button", { name: "Save" }).click();
  await vi.waitFor(() =>
    expect(native.setDisplay).toHaveBeenCalledWith("work", "Office", "#0b8043"),
  );
  await expect.element(look).not.toBeInTheDocument();
  await expect
    .element(screen.getByRole("region", { name: "Calendars" }).getByText("Office"))
    .toBeVisible();

  await screen.getByRole("button", { name: "Name and colour of Office" }).click();
  await screen.getByRole("button", { name: "Use original" }).click();
  await vi.waitFor(() => expect(native.setDisplay).toHaveBeenLastCalledWith("work", null, null));
  await expect
    .element(screen.getByRole("button", { name: "Name and colour of Work" }))
    .toBeInTheDocument();
});

test("a refused name or colour stays in the editor with the reason (T-727)", async () => {
  native.setDisplay.mockResolvedValue(err("invalid_input"));
  const screen = await setup();
  await screen.getByRole("button", { name: "Name and colour of Work" }).click();
  const look = screen.getByRole("region", { name: "Work" });
  await look.getByLabelText("Name", { exact: true }).fill("Office");
  await look.getByRole("button", { name: "Save" }).click();
  await expect.element(look.getByRole("alert")).toBeVisible();
  await expect.element(look).toBeVisible();
});

test("a calendar's panel imports and exports .ics files; a read-only one only exports (T-728)", async () => {
  native.importIcs.mockResolvedValue(ok({ added: 2, skipped: 1 }));
  native.exportIcs.mockResolvedValue(ok(true));
  const screen = await setup();
  await screen.getByRole("button", { name: "Name and colour of Work" }).click();
  const look = screen.getByRole("region", { name: "Work" });
  await look.getByRole("button", { name: "Import .ics file…" }).click();
  await vi.waitFor(() => expect(native.importIcs).toHaveBeenCalledWith("work"));
  await expect.element(look.getByRole("status")).toHaveTextContent("Imported: 2 · Skipped: 1");
  await look.getByRole("button", { name: "Export as .ics file…" }).click();
  await vi.waitFor(() => expect(native.exportIcs).toHaveBeenCalledWith("work", "Work"));
  await expect.element(look.getByRole("status")).toHaveTextContent("Calendar exported.");

  // A cancelled dialog says nothing; a refused import shows its reason.
  native.importIcs.mockResolvedValueOnce(ok(null));
  await look.getByRole("button", { name: "Import .ics file…" }).click();
  await expect.element(look.getByRole("status")).not.toBeInTheDocument();
  native.importIcs.mockResolvedValueOnce(err("invalid_input"));
  await look.getByRole("button", { name: "Import .ics file…" }).click();
  await expect.element(look.getByRole("alert")).toBeVisible();

  await screen.getByRole("button", { name: "Name and colour of Holidays" }).click();
  const holidays = screen.getByRole("region", { name: "Holidays" });
  await expect
    .element(holidays.getByRole("button", { name: "Export as .ics file…" }))
    .toBeVisible();
  await expect
    .element(holidays.getByRole("button", { name: "Import .ics file…" }))
    .not.toBeInTheDocument();
});

test(".ics files dropped on the page are imported, other files are left alone (T-728)", async () => {
  native.importDropped.mockResolvedValue(ok({ added: 1, skipped: 0 }));
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  const drop = (paths: string[], target: Element) => {
    const box = target.getBoundingClientRect();
    window.dispatchEvent(
      new CustomEvent("zephium:work-paths-dropped", {
        detail: { paths, x: box.left + box.width / 2, y: box.top + box.height / 2 },
      }),
    );
  };
  const page = screen.container.querySelector("section.page")!;
  drop(["C:/files/notes.txt"], page);
  drop(["C:/files/team.ics", "C:/files/photo.png", "C:/files/more.ICS"], page);
  await vi.waitFor(() => expect(native.importDropped).toHaveBeenCalledTimes(2));
  expect(native.importDropped.mock.calls).toEqual([
    ["work", "C:/files/team.ics"],
    ["work", "C:/files/more.ICS"],
  ]);
  await expect
    .element(screen.getByRole("status").filter({ hasText: "Imported" }))
    .toHaveTextContent("Imported: 2 · Skipped: 0");
});

test("the Calendar toolbar has no Print button; printing is not offered here (DEC-073)", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "New event" }).first()).toBeVisible();
  const names = [...screen.container.querySelectorAll<HTMLElement>(".toolbar button")].map(
    (button) => button.getAttribute("aria-label") ?? button.textContent?.trim(),
  );
  expect(names).toContain("New event");
  expect(names).not.toContain("Print");
});

// T-761: the week title read '7 – 13 Dec 2…' beside the open editor. It now shows a whole
// form that fits, and switching views changes the words without moving a control (DEC-022).
test("the week title stays whole beside the editor and a view switch moves no control", async () => {
  await page.viewport(1280, 800);
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 11, 9));
  const screen = await render(CalendarPage);
  screen.container.style.cssText = "inline-size:1200px;block-size:760px";
  await screen.getByRole("button", { name: "New event" }).first().click();
  await expect.element(screen.getByRole("form", { name: "New event" })).toBeVisible();
  const toolbar = screen.container.querySelector<HTMLElement>(".toolbar")!;
  const heading = () => toolbar.querySelector<HTMLElement>("h1")!;
  const loading = toolbar.querySelector<HTMLElement>(".status")!;
  await expect.poll(() => loading.textContent).toBe("");
  await expect.poll(() => heading().textContent).toMatch(/7.*13/u);
  // Whole, not cut with an ellipsis; the full range stays its name.
  expect(heading().scrollWidth).toBeLessThanOrEqual(heading().clientWidth);
  expect(heading().getAttribute("aria-label")).toMatch(/7.*13.*2026/u);

  const controls = () =>
    [...toolbar.children]
      .filter((child) => !child.classList.contains("calendar-title"))
      .map((child) => {
        const box = child.getBoundingClientRect();
        return [Math.round(box.left), Math.round(box.top)];
      });
  const before = controls();
  await screen.getByRole("radio", { name: "Month" }).click();
  await expect.poll(() => heading().getAttribute("aria-label")).toMatch(/December 2026/u);
  await expect.poll(() => loading.textContent).toBe("");
  expect(heading().scrollWidth).toBeLessThanOrEqual(heading().clientWidth);
  expect(controls()).toEqual(before);
  await screen.getByRole("radio", { name: "Week" }).click();
  await expect.poll(() => heading().getAttribute("aria-label")).toMatch(/7.*13/u);
  await expect.poll(() => loading.textContent).toBe("");
  expect(controls()).toEqual(before);
});
