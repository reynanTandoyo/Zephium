import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { CalendarEventDraftV1, CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import { formForSlot, formFromEvent, place, type PlacedEvent } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";
import MonthGrid from "../components/MonthGrid.svelte";
import TimeGrid from "../components/TimeGrid.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const calendars = [
  { id: "dav", name: "Home" },
  { id: "google", name: "Google", call: "meet" as const },
  { id: "outlook", name: "Outlook", call: "teams" as const, oneReminder: true },
];

const occurrence = (kind?: string): CalendarOccurrenceV1 => ({
  calendar_id: "google",
  uid: "leave",
  recurrence_id: null,
  summary: "Leave",
  description: "",
  location: "",
  start: "2026-06-10T09:00:00",
  end: "2026-06-10T12:00:00",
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
  ...(kind ? { kind } : {}),
});

function editor(props: { initial: ReturnType<typeof formForSlot>; editing: boolean }) {
  const onsave = vi.fn<(calendar: string, draft: CalendarEventDraftV1) => void>();
  return {
    onsave,
    screen: render(EventEditor, {
      ...props,
      scope: null,
      calendars,
      pending: false,
      fault: null,
      onsave,
      oncancel: () => {},
    }),
  };
}

test("a new event can be made out of office or focus time (T-721)", async () => {
  const form = formForSlot("dav", new Date(2026, 5, 10, 9), new Date(2026, 5, 10, 10));
  const { screen: pending, onsave } = editor({
    initial: { ...form, summary: "Deep work" },
    editing: false,
  });
  const screen = await pending;
  const kind = screen.getByRole("button", { name: "Show as" });
  await expect.element(kind).toHaveTextContent("Event");
  await kind.click();
  await screen.getByRole("option", { name: "Focus time" }).click();
  await screen.getByRole("button", { name: "Save" }).click();
  expect(onsave.mock.calls[0]![1]).toMatchObject({ kind: "focus_time" });

  // Microsoft has no focus time: the choice goes back to an ordinary event.
  await screen.getByRole("button", { name: "Calendar" }).click();
  await screen.getByRole("option", { name: "Outlook" }).click();
  await expect.element(kind).toHaveTextContent("Event");
  await kind.click();
  await expect.element(screen.getByRole("option", { name: "Out of office" })).toBeVisible();
  await expect.element(screen.getByRole("option", { name: "Focus time" })).not.toBeInTheDocument();
  await screen.getByRole("option", { name: "Out of office" }).click();
  await screen.getByRole("button", { name: "Save" }).click();
  expect(onsave.mock.calls[1]).toEqual([
    "outlook",
    expect.objectContaining({ kind: "out_of_office" }),
  ]);
});

test("a Google event keeps the type it was made with (T-721)", async () => {
  const placed = place(occurrence("out_of_office"))!;
  const { screen: pending, onsave } = editor({ initial: formFromEvent(placed), editing: true });
  const screen = await pending;
  const kind = screen.getByRole("button", { name: "Show as" });
  await expect.element(kind).toHaveTextContent("Out of office");
  await expect.element(kind).toBeDisabled();
  await expect
    .element(screen.getByText("Google keeps the type an event was made with."))
    .toBeVisible();
  await screen.getByRole("button", { name: "Save" }).click();
  expect(onsave.mock.calls[0]![1]).toMatchObject({ kind: "out_of_office" });
});

test("away and focus events are marked in the grids (T-721)", async () => {
  const events = [
    place(occurrence("out_of_office")),
    place({
      ...occurrence("focus_time"),
      uid: "focus",
      summary: "Write",
      start: "2026-06-10T13:00:00",
      end: "2026-06-10T15:00:00",
    }),
    place({
      ...occurrence(),
      uid: "plain",
      summary: "Lunch",
      start: "2026-06-10T12:00:00",
      end: "2026-06-10T13:00:00",
    }),
  ].filter((event): event is PlacedEvent => !!event);
  const props = {
    days: [new Date(2026, 5, 10)],
    events,
    writable: false,
    selected: null,
    onselect: () => {},
    oncreate: () => {},
    onmove: () => {},
  };
  const grid = await render(TimeGrid, { props });
  const away = grid.container.querySelector('.event[data-kind="out_of_office"]');
  expect(away?.getAttribute("aria-label")).toMatch(/^Out of office: Leave, /u);
  expect(away?.textContent).toContain("Out of office");
  const focus = grid.container.querySelector('.event[data-kind="focus_time"]');
  expect(focus?.getAttribute("aria-label")).toMatch(/^Focus time: Write, /u);
  const plain = [...grid.container.querySelectorAll(".event")].find((el) =>
    el.textContent?.includes("Lunch"),
  );
  expect(plain?.hasAttribute("data-kind")).toBe(false);
  expect(plain?.getAttribute("aria-label")).toMatch(/^Lunch, /u);
  // Stripes for away, set apart from an ordinary event.
  expect(getComputedStyle(away!).backgroundImage).toContain("repeating-linear-gradient");
  expect(getComputedStyle(plain!).backgroundImage).toBe("none");
  grid.unmount();

  const month = await render(MonthGrid, {
    props: {
      days: Array.from({ length: 7 }, (_, index) => new Date(2026, 5, 8 + index)),
      month: new Date(2026, 5, 1),
      events,
      writable: false,
      selected: null,
      onselect: () => {},
      oncreate: () => {},
      onmove: () => {},
      onopenday: () => {},
    },
  });
  const bar = month.container.querySelector('.bar[data-kind="out_of_office"]');
  expect(bar?.getAttribute("aria-label")).toMatch(/^Out of office: Leave, /u);
});
