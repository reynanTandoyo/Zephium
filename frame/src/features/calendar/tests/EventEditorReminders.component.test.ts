import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
import { formForSlot, type EventForm } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const calendars = [
  { id: "google", name: "Gmail" },
  { id: "microsoft", name: "Office", oneReminder: true },
];

async function setup(patch: Partial<EventForm> = {}) {
  const onsave = vi.fn<(calendar: string, draft: CalendarEventDraftV1) => void>();
  const form = formForSlot("google", new Date(2026, 0, 13, 10), new Date(2026, 0, 13, 11));
  const screen = await render(EventEditor, {
    initial: { ...form, summary: "Review", ...patch },
    editing: false,
    scope: null,
    calendars,
    pending: false,
    fault: null,
    onsave,
    oncancel: () => {},
  });
  const draft = () => onsave.mock.calls.at(-1)![1];
  return { screen, onsave, draft };
}

test("further reminders are added, changed and removed, and all are saved", async () => {
  const { screen, onsave, draft } = await setup({ reminder: "15" });
  const add = screen.getByRole("button", { name: "Add reminder" });
  await add.click();
  await add.click();
  await expect.element(screen.getByRole("button", { name: "Reminder 2" })).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Reminder 3" })).toBeVisible();

  await screen.getByRole("button", { name: "Save" }).click();
  expect(onsave).toHaveBeenCalledTimes(1);
  expect(draft().reminders).toEqual([15, 10, 30]);

  await screen.getByRole("button", { name: "Reminder 2" }).click();
  await screen.getByRole("option", { name: "1 h before" }).click();
  await screen.getByRole("button", { name: "Remove reminder" }).last().click();
  await expect.element(screen.getByRole("button", { name: "Reminder 3" })).not.toBeInTheDocument();
  await screen.getByRole("button", { name: "Save" }).click();
  expect(draft().reminders).toEqual([15, 60]);
});

test("at most five reminders, and none to add before the first is chosen", async () => {
  const empty = await setup();
  await expect.element(empty.screen.getByLabelText("Title")).toBeVisible();
  await expect
    .element(empty.screen.getByRole("button", { name: "Add reminder" }))
    .not.toBeInTheDocument();
  empty.screen.unmount();

  const { screen } = await setup({ reminder: "5", moreReminders: [10, 15, 30] });
  await screen.getByRole("button", { name: "Add reminder" }).click();
  await expect.element(screen.getByRole("button", { name: "Reminder 5" })).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Add reminder" }))
    .not.toBeInTheDocument();
});

test("a reminder time from elsewhere keeps its own choice", async () => {
  const { screen, draft } = await setup({ reminder: "10", moreReminders: [20] });
  await expect
    .element(screen.getByRole("button", { name: "Reminder 2" }))
    .toHaveTextContent("20 min before");
  await screen.getByRole("button", { name: "Save" }).click();
  expect(draft().reminders).toEqual([10, 20]);
});

test("a Microsoft calendar offers no further reminders", async () => {
  const { screen } = await setup({ calendarId: "microsoft", reminder: "10" });
  await expect
    .element(screen.getByText("Microsoft calendars keep one reminder per event."))
    .toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Add reminder" }))
    .not.toBeInTheDocument();
});
