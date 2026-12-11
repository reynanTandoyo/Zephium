import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { CalendarEventDraftV1 } from "$shared/ipc/bindings";
import { formForSlot } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const ROOM = "https://zoom.us/j/1234567890";
const calendars = [
  { id: "google", name: "Gmail", call: "meet" as const },
  { id: "microsoft", name: "Office", call: "teams" as const },
  { id: "dav", name: "Personal", call: null },
];

async function setup(props: { calendarId?: string; editing?: boolean; room?: string } = {}) {
  const onsave = vi.fn<(calendar: string, draft: CalendarEventDraftV1) => void>();
  const start = new Date(2026, 0, 13, 10);
  const screen = await render(EventEditor, {
    initial: { ...formForSlot(props.calendarId ?? "google", start, new Date(2026, 0, 13, 11)) },
    editing: props.editing ?? false,
    scope: null,
    calendars,
    room: props.room ?? "",
    pending: false,
    fault: null,
    onsave,
    oncancel: () => {},
  });
  return { screen, onsave };
}

test("a Google event can ask for a Meet call, which is sent with the new event", async () => {
  const { screen, onsave } = await setup({ room: ROOM });
  const meet = screen.getByRole("switch", { name: "Add a Google Meet call" });
  await expect.element(meet).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Add my meeting room" })).toBeVisible();

  await meet.click();
  await expect
    .element(screen.getByText("The call link appears once the event is saved."))
    .toBeVisible();
  // One call per event: the room is not offered while the Meet call is on.
  await expect
    .element(screen.getByRole("button", { name: "Add my meeting room" }))
    .not.toBeInTheDocument();

  await screen.getByLabelText("Title").fill("Sync");
  await screen.getByRole("button", { name: "Save" }).click();
  expect(onsave).toHaveBeenCalledTimes(1);
  const [calendar, draft] = onsave.mock.calls[0]!;
  expect(calendar).toBe("google");
  expect(draft.online_meeting).toBe(true);
});

test("a Microsoft calendar offers a Teams meeting", async () => {
  const { screen } = await setup({ calendarId: "microsoft" });
  await expect.element(screen.getByRole("switch", { name: "Add a Teams meeting" })).toBeVisible();
});

test("a CalDAV event gets the person's own room in its notes, never a call request", async () => {
  const { screen, onsave } = await setup({ calendarId: "dav", room: ROOM });
  await expect.element(screen.getByLabelText("Title")).toBeVisible();
  expect(screen.container.textContent).not.toMatch(/Meet|Teams/u);
  await screen.getByLabelText("Notes").fill("Agenda");
  await screen.getByRole("button", { name: "Add my meeting room" }).click();
  await expect.element(screen.getByLabelText("Notes")).toHaveValue(`Agenda\n\n${ROOM}`);
  // Added once: the button goes away while the notes hold the room.
  await expect
    .element(screen.getByRole("button", { name: "Add my meeting room" }))
    .not.toBeInTheDocument();

  await screen.getByLabelText("Title").fill("Call");
  await screen.getByRole("button", { name: "Save" }).click();
  const [, draft] = onsave.mock.calls[0]!;
  expect(draft.online_meeting).toBeUndefined();
  expect(draft.description).toContain(ROOM);
});

test("nothing about a call shows without a room on CalDAV, or when changing an event", async () => {
  const dav = await setup({ calendarId: "dav" });
  await expect.element(dav.screen.getByLabelText("Title")).toBeVisible();
  expect(dav.screen.container.querySelector(".call")).toBeNull();
  dav.screen.unmount();

  const editing = await setup({ editing: true });
  await expect.element(editing.screen.getByLabelText("Title")).toBeVisible();
  await expect
    .element(editing.screen.getByRole("switch", { name: "Add a Google Meet call" }))
    .not.toBeInTheDocument();
});
