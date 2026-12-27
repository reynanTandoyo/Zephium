// Making, changing, moving and deleting events, and the tasks made from them.
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import "$styles/global.css";
import type { CalendarEventDraftV1, CalendarV1 } from "$shared/ipc/bindings";
import { dayKey, parseEventUrl } from "$domain/calendar";
import { native } from "./calendar-native";
import { at, eventButton, resetCalendar, setup, startServer, today } from "./calendar-page";

// These tests drive the full editor; quick add (T-719) has its own test.
vi.mock("$domain/preferences", async (importOriginal) => {
  const real = await importOriginal<typeof import("$domain/preferences")>();
  const value: typeof real.preferences.value = (key) =>
    key === "calendar.quick_create" ? "false" : real.preferences.value(key);
  return { ...real, preferences: { ...real.preferences, value } };
});
vi.mock("$shared/ipc/bindings", async () => (await import("./calendar-native")).nativeBindings());
vi.mock("$domain/resources", async () => (await import("./calendar-native")).resources);
vi.mock("$domain/tabs", async () => (await import("./calendar-native")).profileTabs);

beforeEach(startServer);
afterEach(resetCalendar);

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
