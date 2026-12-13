import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type {
  CalendarAccountV1,
  CalendarEventDraftV1,
  CalendarOccurrenceV1,
  CalendarV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { calendar } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";

const accounts: CalendarAccountV1[] = [
  {
    id: "acc-1",
    name: "Work",
    kind: "caldav",
    server_url: "https://cal.example.com/dav",
    username: "me@example.com",
  },
];

const calendars: CalendarV1[] = [
  {
    id: "work",
    account_id: "acc-1",
    url: "https://cal.example.com/dav/work/",
    name: "Team",
    color: "#3b82f6",
    visible: true,
    read_only: false,
  },
  {
    id: "readonly",
    account_id: "acc-1",
    url: "https://cal.example.com/dav/ro/",
    name: "Holidays",
    color: "#10b981",
    visible: true,
    read_only: true,
  },
];

const baseEvent: CalendarOccurrenceV1 = {
  calendar_id: "work",
  uid: "evt-1",
  recurrence_id: null,
  summary: "Design review",
  description: "",
  location: "",
  url: null,
  start: "2026-06-10T10:00:00",
  end: "2026-06-10T11:00:00",
  all_day: false,
  time_zone: null,
  color: "#3b82f6",
  read_only: false,
  recurring: false,
  rrule: null,
  organizer: null,
  attendees: [],
  kind: null,
  reminders: [],
  conference_url: null,
};

const readOnlyEvent: CalendarOccurrenceV1 = {
  ...baseEvent,
  calendar_id: "readonly",
  uid: "evt-ro",
  summary: "Company holiday",
  start: "2026-06-10T13:00:00",
  end: "2026-06-10T14:00:00",
  color: "#10b981",
  read_only: true,
};

const native = vi.hoisted(() => ({
  occurrences: [] as CalendarOccurrenceV1[],
  created: [] as [string, CalendarEventDraftV1][],
  deleted: [] as [string, string][],
}));
const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(accounts),
    calendarCalendars: async () => ok(calendars),
    calendarEvents: async () => ok({ occurrences: native.occurrences, truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
    calendarCreateEvent: async (id: string, draft: CalendarEventDraftV1) => {
      native.created.push([id, draft]);
      return ok({ calendar_id: id, uid: "new-event" });
    },
    calendarDeleteEvent: async (calendarId: string, uid: string) => {
      native.deleted.push([calendarId, uid]);
      return ok(null);
    },
  });
});

async function mount(view: "week" | "month" | "agenda" = "week") {
  calendar.setView(view);
  calendar.setAnchor(new Date(2026, 5, 10));
  await page.viewport(1400, 900);
  const host = document.createElement("div");
  host.style.width = "1100px";
  host.style.height = "720px";
  document.body.append(host);
  const screen = await render(CalendarPage, { target: host });
  await vi.waitFor(() => expect(calendar.writableCalendars().length).toBeGreaterThan(0));
  if (view === "week") {
    await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(7));
  }
  return { host, screen };
}

function rightClick(el: Element, clientX?: number, clientY?: number) {
  const box = el.getBoundingClientRect();
  el.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: clientX ?? box.left + box.width / 2,
      clientY: clientY ?? box.top + box.height / 2,
    }),
  );
}

beforeEach(() => {
  native.occurrences = [baseEvent, readOnlyEvent];
  native.created = [];
  native.deleted = [];
});

afterEach(() => {
  calendar.dispose();
  document.body.innerHTML = "";
});

test("right-clicking an event in week view opens the shared menu; Edit and Delete work (T-904)", async () => {
  const { host, screen } = await mount("week");
  await vi.waitFor(() => expect(host.querySelectorAll("button.event").length).toBe(2));

  const eventBtn = Array.from(host.querySelectorAll<HTMLButtonElement>("button.event")).find((b) =>
    b.textContent?.includes("Design review"),
  )!;
  rightClick(eventBtn);

  await expect.element(page.getByRole("menuitem", { name: m.calendar_menu_open() })).toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: m.calendar_edit() })).toBeVisible();
  await expect
    .element(page.getByRole("menuitem", { name: m.calendar_duplicate() }))
    .toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: m.calendar_delete() })).toBeVisible();

  await page.getByRole("menuitem", { name: m.calendar_edit() }).click();
  await expect.element(screen.getByRole("form", { name: m.calendar_edit_title() })).toBeVisible();

  rightClick(eventBtn);
  await page.getByRole("menuitem", { name: m.calendar_delete() }).click();
  await expect.element(screen.getByText(m.calendar_delete_confirm())).toBeVisible();
  expect(native.deleted).toHaveLength(0);
  screen.unmount();
});

test("right-clicking a read-only event disables Edit and Delete (T-904)", async () => {
  const { host, screen } = await mount("week");
  await vi.waitFor(() => expect(host.querySelectorAll("button.event").length).toBe(2));

  const roBtn = Array.from(host.querySelectorAll<HTMLButtonElement>("button.event")).find((b) =>
    b.textContent?.includes("Company holiday"),
  )!;
  rightClick(roBtn);

  const editItem = page.getByRole("menuitem", { name: m.calendar_edit() });
  const deleteItem = page.getByRole("menuitem", { name: m.calendar_delete() });
  await expect.element(editItem).toHaveAttribute("aria-disabled", "true");
  await expect.element(deleteItem).toHaveAttribute("aria-disabled", "true");
  screen.unmount();
});

test("right-clicking an empty slot opens New event here and Open this day (T-904)", async () => {
  const { host, screen } = await mount("week");
  await vi.waitFor(() => expect(host.querySelectorAll("button.event").length).toBe(2));
  const column = host.querySelectorAll<HTMLElement>(".column")[2]!;
  const box = column.getBoundingClientRect();
  // 48 px per hour -> 08:00 is ~384px below column top.
  rightClick(column, box.left + 20, box.top + 384);

  await page.getByRole("menuitem", { name: m.calendar_menu_new_here() }).click();
  await expect.element(screen.getByRole("form", { name: m.calendar_quick_title() })).toBeVisible();

  rightClick(column, box.left + 20, box.top + 384);
  await page.getByRole("menuitem", { name: m.calendar_menu_go_to_day() }).click();
  await vi.waitFor(() => expect(calendar.view()).toBe("day"));
  screen.unmount();
});

test("month view: right-click an event bar or empty day cell opens the calendar menus (T-905)", async () => {
  const { host, screen } = await mount("month");
  await vi.waitFor(() => expect(host.querySelectorAll("button.bar").length).toBeGreaterThan(0));

  const bar = Array.from(host.querySelectorAll<HTMLButtonElement>("button.bar")).find((b) =>
    b.textContent?.includes("Design review"),
  )!;
  rightClick(bar);
  await expect.element(page.getByRole("menuitem", { name: m.calendar_edit() })).toBeVisible();

  const emptyCell = host.querySelector<HTMLElement>('.cell[data-day="2026-06-12"]')!;
  rightClick(emptyCell);
  await page.getByRole("menuitem", { name: m.calendar_menu_new_here() }).click();
  await expect.element(screen.getByRole("form", { name: m.calendar_new_title() })).toBeVisible();
  screen.unmount();
});

test("agenda view: right-click a row opens the event menu and Open shows details (T-905)", async () => {
  const { host, screen } = await mount("agenda");
  await vi.waitFor(() => expect(host.querySelectorAll("button.row").length).toBe(2));

  const row = Array.from(host.querySelectorAll<HTMLButtonElement>("button.row")).find((b) =>
    b.textContent?.includes("Design review"),
  )!;
  rightClick(row);
  await page.getByRole("menuitem", { name: m.calendar_menu_open() }).click();
  await expect.element(screen.getByRole("heading", { name: "Design review" })).toBeVisible();
  screen.unmount();
});
