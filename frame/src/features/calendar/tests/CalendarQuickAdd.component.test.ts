import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarEventDraftV1, CalendarV1 } from "$shared/ipc/bindings";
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
];

const native = vi.hoisted(() => ({
  created: [] as [string, CalendarEventDraftV1][],
}));
const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(accounts),
    calendarCalendars: async () => ok(calendars),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
    calendarCreateEvent: async (id: string, draft: CalendarEventDraftV1) => {
      native.created.push([id, draft]);
      return ok({ calendar_id: id, uid: "new-event" });
    },
  });
});

async function mount() {
  await page.viewport(1400, 900);
  const host = document.createElement("div");
  host.style.width = "1100px";
  host.style.height = "720px";
  document.body.append(host);
  const screen = await render(CalendarPage, { target: host });
  await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(7));
  const column = host.querySelectorAll<HTMLElement>(".column")[2]!;
  return { host, screen, column };
}

const card = (screen: Awaited<ReturnType<typeof mount>>["screen"]) =>
  screen.getByRole("form", { name: m.calendar_quick_title() });
const editor = (screen: Awaited<ReturnType<typeof mount>>["screen"]) =>
  screen.getByRole("form", { name: m.calendar_new_title() });

beforeEach(() => {
  native.created = [];
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 5, 10));
});

afterEach(() => {
  calendar.dispose();
  document.body.innerHTML = "";
});

test("a click opens the quick card, and the typed time is saved (T-719)", async () => {
  const { host, screen, column } = await mount();
  // 394 px into a 48 px-per-hour column is 08:12, snapped to 08:15.
  await page.elementLocator(column).click({ position: { x: 20, y: 394 } });
  await expect.element(card(screen)).toBeVisible();
  await expect.element(editor(screen)).not.toBeInTheDocument();
  expect(host.querySelector("aside.panel")).toBeNull();
  const title = screen.getByLabelText(m.calendar_field_title());
  await vi.waitFor(() => expect(document.activeElement).toBe(title.element()));
  await expect.element(card(screen)).toHaveTextContent("In Team");

  await userEvent.keyboard("Lunch 1pm for 90 min");
  // The placeholder follows what was read.
  await vi.waitFor(() =>
    expect(host.querySelector(".placeholder")?.textContent?.trim()).toBe("Lunch"),
  );
  // The card stays inside the view, beside the placeholder.
  const view = host.querySelector<HTMLElement>(".view")!.getBoundingClientRect();
  const box = card(screen).element().getBoundingClientRect();
  expect(box.left).toBeGreaterThanOrEqual(view.left);
  expect(box.right).toBeLessThanOrEqual(view.right);
  expect(box.bottom).toBeLessThanOrEqual(view.bottom);

  await userEvent.keyboard("{Enter}");
  await vi.waitFor(() => expect(native.created).toHaveLength(1));
  const [id, draft] = native.created[0]!;
  expect(id).toBe("work");
  expect(draft.summary).toBe("Lunch");
  expect(draft.all_day).toBe(false);
  expect(draft.start.slice(11, 16)).toBe("13:00");
  expect(draft.end.slice(11, 16)).toBe("14:30");
  expect(draft.start.slice(0, 10)).toBe(draft.end.slice(0, 10));
  await expect.element(card(screen)).not.toBeInTheDocument();
  expect(host.querySelector(".placeholder")).toBeNull();
  screen.unmount();
});

test("More options carries the text into the full editor, Escape closes (T-719)", async () => {
  const { host, screen, column } = await mount();
  await page.elementLocator(column).click({ position: { x: 20, y: 394 } });
  await expect.element(card(screen)).toBeVisible();
  await screen.getByLabelText(m.calendar_field_title()).fill("Review");
  await screen.getByRole("button", { name: m.calendar_quick_more() }).click();
  await expect.element(editor(screen)).toBeVisible();
  await expect.element(card(screen)).not.toBeInTheDocument();
  await expect.element(screen.getByLabelText(m.calendar_field_title())).toHaveValue("Review");
  await expect.element(screen.getByLabelText(m.calendar_field_start_time())).toHaveValue("08:15");
  await userEvent.keyboard("{Escape}");
  await expect.element(editor(screen)).not.toBeInTheDocument();

  await page.elementLocator(column).click({ position: { x: 20, y: 480 } });
  await expect.element(card(screen)).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect.element(card(screen)).not.toBeInTheDocument();
  expect(host.querySelector(".placeholder")).toBeNull();
  expect(native.created).toHaveLength(0);
  screen.unmount();
});

test("Escape cancels the quick card even when focus left it (T-832)", async () => {
  const { host, screen, column } = await mount();
  await page.elementLocator(column).click({ position: { x: 20, y: 394 } });
  await expect.element(card(screen)).toBeVisible();
  expect(host.querySelector(".placeholder")).not.toBeNull();

  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard("{Escape}");
  await expect.element(card(screen)).not.toBeInTheDocument();
  expect(host.querySelector(".placeholder")).toBeNull();
  expect(native.created).toHaveLength(0);
  screen.unmount();
});

test("Cancel closes the quick card (T-832)", async () => {
  const { host, screen, column } = await mount();
  await page.elementLocator(column).click({ position: { x: 20, y: 394 } });
  await expect.element(card(screen)).toBeVisible();
  expect(host.querySelector(".placeholder")).not.toBeNull();

  const cancelBtn = screen.getByRole("button", { name: m.action_cancel() });
  const saveBtn = screen.getByRole("button", { name: m.calendar_save() });
  // Action row stays on one line (DEC-022).
  expect(
    Math.abs(
      cancelBtn.element().getBoundingClientRect().top -
        saveBtn.element().getBoundingClientRect().top,
    ),
  ).toBeLessThanOrEqual(2);

  await cancelBtn.click();
  await expect.element(card(screen)).not.toBeInTheDocument();
  expect(host.querySelector(".placeholder")).toBeNull();
  expect(native.created).toHaveLength(0);
  screen.unmount();
});

test("Escape cancels a quick card opened by dragging across a time slot (T-832)", async () => {
  const { host, screen, column } = await mount();
  await vi.waitFor(() => expect(calendar.writableCalendars().length).toBeGreaterThan(0));
  column.setPointerCapture = () => {};
  const box = column.getBoundingClientRect();
  const x = box.left + 20;
  const startY = box.top + 384; // 08:00
  const endY = box.top + 480; // 10:00

  column.dispatchEvent(
    new PointerEvent("pointerdown", {
      bubbles: true,
      button: 0,
      pointerId: 1,
      clientX: x,
      clientY: startY,
    }),
  );
  column.dispatchEvent(
    new PointerEvent("pointermove", {
      bubbles: true,
      button: 0,
      pointerId: 1,
      clientX: x,
      clientY: endY,
    }),
  );
  column.dispatchEvent(
    new PointerEvent("pointerup", {
      bubbles: true,
      button: 0,
      pointerId: 1,
      clientX: x,
      clientY: endY,
    }),
  );

  await expect.element(card(screen)).toBeVisible();
  expect(host.querySelector(".placeholder")).not.toBeNull();

  (document.activeElement as HTMLElement | null)?.blur();
  await userEvent.keyboard("{Escape}");
  await expect.element(card(screen)).not.toBeInTheDocument();
  expect(host.querySelector(".placeholder")).toBeNull();
  expect(native.created).toHaveLength(0);
  screen.unmount();
});
