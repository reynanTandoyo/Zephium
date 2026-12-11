import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { formForSlot } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

async function setup(allDay = false) {
  return render(EventEditor, {
    initial: {
      ...formForSlot("work", new Date(2026, 10, 12, 18, 0), new Date(2026, 10, 12, 19, 30)),
      allDay,
      summary: "Review",
    },
    editing: false,
    scope: null,
    calendars: [{ id: "work", name: "Work" }],
    pending: false,
    fault: null,
    onsave: () => {},
    oncancel: () => {},
  });
}

test("changing the start date moves the end by the same amount", async () => {
  const screen = await setup();
  await screen.getByLabelText("Start date").fill("2026-11-26");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("2026-11-26");
  await expect.element(screen.getByLabelText("End time")).toHaveValue("19:30");
});

test("changing the start time moves the end and keeps the length across midnight", async () => {
  const screen = await setup();
  await screen.getByLabelText("Start time").fill("23:00");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("2026-11-13");
  await expect.element(screen.getByLabelText("End time")).toHaveValue("00:30");
});

test("an all-day event keeps its day count when the start moves", async () => {
  const screen = await setup(true);
  await screen.getByLabelText("Start date").fill("2026-11-26");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("2026-11-26");
});
