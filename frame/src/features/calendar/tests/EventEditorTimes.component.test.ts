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

// The fields write dates day.month.year and times 24-hour by default (T-738).
test("changing the start date moves the end by the same amount", async () => {
  const screen = await setup();
  await expect.element(screen.getByLabelText("Start date")).toHaveValue("12.11.2026");
  await expect.element(screen.getByLabelText("Start time")).toHaveValue("18:00");
  await screen.getByLabelText("Start date").fill("26.11.2026");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("26.11.2026");
  await expect.element(screen.getByLabelText("End time")).toHaveValue("19:30");
});

test("changing the start time moves the end and keeps the length across midnight", async () => {
  const screen = await setup();
  await screen.getByLabelText("Start time").fill("23:00");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("13.11.2026");
  await expect.element(screen.getByLabelText("End time")).toHaveValue("00:30");
});

test("an all-day event keeps its day count when the start moves", async () => {
  const screen = await setup(true);
  await screen.getByLabelText("Start date").fill("2026-11-26");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("26.11.2026");
});

test("the start date is picked from the field's own month, not the WebView's (T-738)", async () => {
  const screen = await setup();
  const start = screen.getByLabelText("Start date");
  await expect.element(start).toHaveAttribute("type", "text");
  await screen.getByRole("button", { name: "Choose a date" }).first().click();
  const month = screen.getByRole("dialog", { name: "Choose a date" });
  await expect.element(month).toBeVisible();
  // English with day-first dates names the days as en-GB does.
  const day = new Intl.DateTimeFormat("en-GB", { dateStyle: "full" }).format(
    new Date(2026, 10, 20),
  );
  await month.getByRole("button", { name: day, exact: true }).click();
  await expect.element(month).not.toBeInTheDocument();
  await expect.element(start).toHaveValue("20.11.2026");
  await expect.element(screen.getByLabelText("End date")).toHaveValue("20.11.2026");
});
