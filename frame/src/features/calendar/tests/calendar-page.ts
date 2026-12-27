import { vi } from "vitest";
import { page } from "vitest/browser";
import { cleanup, render } from "vitest-browser-svelte";
import type {
  CalendarAccountV1,
  CalendarEventDraftV1,
  CalendarOccurrenceV1,
} from "$shared/ipc/bindings";
import { calendar, dayKey, eventOpen, newEvent, startOfDay } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";
import { err, native, ok, type Server } from "./calendar-native";

export const today = startOfDay(new Date());
export const at = (time: string) => `${dayKey(today)}T${time}`;

export const occurrence = (patch: Partial<CalendarOccurrenceV1>): CalendarOccurrenceV1 => ({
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

export function freshServer(): Server {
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

/** Gives the test a fresh server with its events; for `beforeEach`. */
export function startServer() {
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
}

/** Closes the page and puts the calendar back; for `afterEach`. */
export function resetCalendar() {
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
}

export async function setup() {
  await page.viewport(1400, 900);
  const screen = await render(CalendarPage);
  screen.container.style.cssText = "inline-size:1380px;block-size:860px";
  return screen;
}

export const eventButton = (screen: Awaited<ReturnType<typeof setup>>, name: RegExp) =>
  screen.getByRole("button", { name }).first();
