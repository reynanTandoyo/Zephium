import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { cleanup, render } from "vitest-browser-svelte";
import type {
  CalendarAccountV1,
  CalendarEventDraftV1,
  CalendarOccurrenceV1,
  CalendarV1,
} from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { calendar, parseEventUrl, TASK_DRAG } from "$domain/calendar";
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
];

type Block = {
  date: string;
  time: string;
  minutes: number;
  context: { url: string; title: string };
};

const native = vi.hoisted(() => ({
  created: [] as [string, CalendarEventDraftV1][],
  events: [] as CalendarOccurrenceV1[],
  blocked: [] as [string, Block][],
}));
const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(accounts),
    calendarCalendars: async () => ok(calendars),
    calendarEvents: async () => ok({ occurrences: [...native.events], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
    calendarCreateEvent: async (id: string, draft: CalendarEventDraftV1) => {
      native.created.push([id, draft]);
      const uid = `block-${native.created.length}`;
      native.events.push({
        calendar_id: id,
        uid,
        recurrence_id: null,
        summary: draft.summary,
        description: "",
        location: "",
        start: draft.start,
        end: draft.end,
        all_day: false,
        tzid: null,
        color: "#3b82f6",
        status: "confirmed",
        recurring: false,
        read_only: false,
        url: null,
        organizer: null,
        attendees: [],
        reminders: [],
      });
      return ok({ calendar_id: id, uid });
    },
  });
});

const rows = [
  {
    id: "task-1",
    title: "Write report",
    status: "open",
    pending: false,
    duration: 90,
    dueDate: null,
    dueTime: null,
  },
  {
    id: "task-2",
    title: "Call the bank",
    status: "open",
    pending: false,
    duration: null,
    dueDate: null,
    dueTime: null,
  },
  {
    id: "task-3",
    title: "Done already",
    status: "done",
    pending: false,
    duration: null,
    dueDate: null,
    dueTime: null,
  },
];

vi.mock("$domain/resources", () => ({
  taskSession: () => ({
    rows,
    loading: false,
    failure: null,
    start: async () => {},
    stop: () => {},
    timeBlock: async (id: string, block: Block) => {
      native.blocked.push([id, block]);
      return true;
    },
  }),
  findLinkedTask: async () => ({ ok: true, id: null }),
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000701", name: "Alex", kind: "default" }) },
}));

async function mount() {
  await page.viewport(1400, 900);
  const host = document.createElement("div");
  host.style.width = "1100px";
  host.style.height = "720px";
  document.body.append(host);
  const screen = await render(CalendarPage, { target: host });
  await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(7));
  await screen.getByRole("button", { name: m.calendar_tasks() }).click();
  await expect.element(screen.getByRole("region", { name: m.calendar_tasks() })).toBeVisible();
  return { host, screen };
}

beforeEach(() => {
  native.created = [];
  native.events = [];
  native.blocked = [];
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 5, 10));
});

afterEach(() => {
  cleanup();
  calendar.dispose();
  document.body.innerHTML = "";
});

test("the drawer lists open tasks only (T-724)", async () => {
  const { host, screen } = await mount();
  const listed = [...host.querySelectorAll("[data-task-id]")].map((row) => row.textContent?.trim());
  expect(listed).toEqual(["Write report", "Call the bank"]);
  screen.unmount();
});

test("a task dropped on a slot becomes a block of its length, linked back (T-724)", async () => {
  const { host, screen } = await mount();
  const row = host.querySelector<HTMLElement>('[data-task-id="task-1"]')!;
  const column = host.querySelector<HTMLElement>('.column[data-day="2026-06-10"]')!;
  const box = column.getBoundingClientRect();
  const transfer = new DataTransfer();
  row.dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: transfer }));
  expect(transfer.types).toContain(TASK_DRAG);
  // 480 px into a 48 px-per-hour column is 10:00.
  const point = { clientX: box.left + 20, clientY: box.top + 480, bubbles: true, cancelable: true };
  column.dispatchEvent(new DragEvent("dragover", { ...point, dataTransfer: transfer }));
  await vi.waitFor(() => expect(column.querySelector(".drop")).not.toBeNull());
  column.dispatchEvent(new DragEvent("drop", { ...point, dataTransfer: transfer }));

  await vi.waitFor(() => expect(native.created).toHaveLength(1));
  const [id, draft] = native.created[0]!;
  expect(id).toBe("work");
  expect(draft.summary).toBe("Write report");
  expect(draft.start.slice(0, 16)).toBe("2026-06-10T10:00");
  expect(draft.end.slice(11, 16)).toBe("11:30");
  expect(column.querySelector(".drop")).toBeNull();

  await vi.waitFor(() => expect(native.blocked).toHaveLength(1));
  const [task, block] = native.blocked[0]!;
  expect(task).toBe("task-1");
  expect(block).toMatchObject({ date: "2026-06-10", time: "10:00", minutes: 90 });
  expect(parseEventUrl(block.context.url)).toMatchObject({ calendarId: "work", uid: "block-1" });
  screen.unmount();
});

test("the schedule button blocks an hour without a drag (T-724)", async () => {
  const { screen } = await mount();
  await screen
    .getByRole("button", { name: m.calendar_tasks_schedule({ title: "Call the bank" }) })
    .click();
  await vi.waitFor(() => expect(native.created).toHaveLength(1));
  const draft = native.created[0]![1];
  expect(draft.summary).toBe("Call the bank");
  expect(draft.start.slice(0, 16)).toBe("2026-06-10T09:00");
  expect(draft.end.slice(11, 16)).toBe("10:00");
  await vi.waitFor(() => expect(native.blocked[0]?.[0]).toBe("task-2"));
  screen.unmount();
});

test("other drags are not taken as tasks (T-724)", async () => {
  const { host, screen } = await mount();
  const column = host.querySelector<HTMLElement>('.column[data-day="2026-06-10"]')!;
  const box = column.getBoundingClientRect();
  const transfer = new DataTransfer();
  transfer.setData("text/plain", "hello");
  const point = { clientX: box.left + 20, clientY: box.top + 480, bubbles: true, cancelable: true };
  column.dispatchEvent(new DragEvent("dragover", { ...point, dataTransfer: transfer }));
  column.dispatchEvent(new DragEvent("drop", { ...point, dataTransfer: transfer }));
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(column.querySelector(".drop")).toBeNull();
  expect(native.created).toHaveLength(0);
  screen.unmount();
});
