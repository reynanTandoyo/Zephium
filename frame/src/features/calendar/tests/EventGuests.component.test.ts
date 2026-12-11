import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarEventDraftV1, CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import { formForSlot, formFromEvent, place } from "$domain/calendar";
import EventDetails from "../components/EventDetails.svelte";
import EventEditor from "../components/EventEditor.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const meeting: CalendarOccurrenceV1 = {
  calendar_id: "work",
  uid: "sync",
  recurrence_id: null,
  summary: "Sync",
  description: "",
  location: "",
  start: "2026-06-10T09:00:00",
  end: "2026-06-10T10:00:00",
  all_day: false,
  tzid: null,
  color: "#3b82f6",
  status: "confirmed",
  recurring: false,
  read_only: false,
  url: null,
  organizer: { email: "ann@example.com", name: null, partstat: "accepted" },
  attendees: [
    { email: "bob@example.com", name: "Bob", partstat: "accepted" },
    { email: "eve@example.com", name: null, partstat: "tentative" },
  ],
  reminders: [],
};

function editor(props: Record<string, unknown>) {
  const onsave = vi.fn<(calendar: string, draft: CalendarEventDraftV1) => void>();
  const screen = render(EventEditor, {
    scope: null,
    calendars: [{ id: "work", name: "Work" }],
    pending: false,
    fault: null,
    onsave,
    oncancel: () => {},
    ...props,
  } as never);
  return { screen, onsave };
}

test("guests are added, checked and removed before they are invited (T-718)", async () => {
  const form = formForSlot("work", new Date(2026, 5, 10, 9), new Date(2026, 5, 10, 10));
  const { screen: pending, onsave } = editor({
    initial: { ...form, summary: "Kickoff" },
    editing: false,
    guestsAllowed: true,
  });
  const screen = await pending;
  const field = screen.getByRole("textbox", { name: "Add guest" });
  await field.fill("nope");
  await userEvent.keyboard("{Enter}");
  await expect.element(screen.getByText("Enter an email address.")).toBeVisible();
  // Enter in the field adds; it does not save the event.
  expect(onsave).not.toHaveBeenCalled();

  await field.fill("bob@example.com, mailto:carol@example.org; BOB@example.com");
  await userEvent.keyboard("{Enter}");
  await expect.element(screen.getByText("bob@example.com")).toBeVisible();
  await expect.element(screen.getByText("carol@example.org")).toBeVisible();
  await expect.element(field).toHaveValue("");
  await expect
    .element(screen.getByText("Guests get an invitation from your calendar account when you save."))
    .toBeVisible();
  await screen.getByRole("button", { name: "Remove carol@example.org" }).click();
  await screen.getByRole("button", { name: "Save" }).click();
  expect(onsave.mock.calls[0]![1].attendees).toEqual(["bob@example.com"]);
});

test("an organizer's event shows replies; untouched guests are not sent (T-718)", async () => {
  const placed = place(meeting)!;
  const { screen: pending, onsave } = editor({
    initial: formFromEvent(placed),
    editing: true,
    guestsAllowed: true,
    people: meeting.attendees,
  });
  const screen = await pending;
  await expect.element(screen.getByText("Going")).toBeVisible();
  await expect.element(screen.getByText("Maybe")).toBeVisible();
  await screen.getByRole("button", { name: "Save" }).click();
  expect("attendees" in onsave.mock.calls[0]![1]).toBe(false);
  screen.unmount();

  // Someone else's meeting: the guests cannot be changed here.
  const other = await editor({
    initial: formFromEvent(placed),
    editing: true,
    guestsAllowed: false,
    people: meeting.attendees,
  }).screen;
  await expect.element(other.getByRole("textbox", { name: "Add guest" })).not.toBeInTheDocument();
});

test("the details list each guest's reply (T-718)", async () => {
  const screen = await render(EventDetails, {
    event: place(meeting)!,
    calendarName: "Work",
    pending: false,
    fault: null,
    onedit: () => {},
    ondelete: () => {},
    onjoin: () => {},
    onclose: () => {},
  } as never);
  await expect.element(screen.getByText("Going")).toBeVisible();
  await expect.element(screen.getByText("Maybe")).toBeVisible();
});
