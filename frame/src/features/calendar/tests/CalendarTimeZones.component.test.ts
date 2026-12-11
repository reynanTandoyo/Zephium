import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
import { formForSlot } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";
import TimeGrid from "../components/TimeGrid.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

test("an event's times can be written in a picked time zone (T-722)", async () => {
  const onsave = vi.fn<(calendar: string, draft: CalendarEventDraftV1) => void>();
  const form = formForSlot("work", new Date(2026, 0, 13, 9), new Date(2026, 0, 13, 10));
  const screen = await render(EventEditor, {
    initial: { ...form, summary: "Call with NYC" },
    editing: false,
    scope: null,
    calendars: [{ id: "work", name: "Work" }],
    pending: false,
    fault: null,
    onsave,
    oncancel: () => {},
  });
  const zone = screen.getByRole("button", { name: "Time zone" });
  await expect.element(zone).toHaveTextContent("This computer");
  await zone.click();
  await screen.getByRole("option", { name: "America / New York" }).click();
  await expect.element(zone).toHaveTextContent("America / New York");
  await screen.getByRole("button", { name: "Save" }).click();
  const [, draft] = onsave.mock.calls[0]!;
  expect(draft).toMatchObject({
    start: "2026-01-13T09:00:00",
    end: "2026-01-13T10:00:00",
    tzid: "America/New_York",
  });

  // A whole-day event has no zone to pick.
  await screen.getByRole("switch", { name: "All day" }).click();
  await expect.element(screen.getByRole("button", { name: "Time zone" })).not.toBeInTheDocument();
});

test("the grid shows a second zone's hours beside its own (T-722)", async () => {
  const props = {
    days: [new Date(2026, 0, 13)],
    events: [],
    writable: false,
    selected: null,
    onselect: () => {},
    oncreate: () => {},
    onmove: () => {},
  };
  const screen = await render(TimeGrid, { props: { ...props, secondZone: "Asia/Kolkata" } });
  await expect.element(screen.getByTitle("Asia/Kolkata")).toBeVisible();
  const seconds = screen.container.querySelectorAll(".hour-label.second");
  expect(seconds).toHaveLength(23);
  // India is off by half an hour from most zones, so its labels carry minutes.
  expect([...seconds].every((label) => /30/u.test(label.textContent ?? ""))).toBe(true);
  screen.unmount();

  const plain = await render(TimeGrid, { props });
  expect(plain.container.querySelectorAll(".hour-label.second")).toHaveLength(0);
  expect(plain.container.querySelector(".zones")).toBeNull();
});
