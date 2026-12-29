// An outside .ics file asks which calendar, and writes nothing before a yes (T-1543).
import { afterEach, beforeEach, expect, test, vi } from "vitest";

import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import { calendarIncoming } from "$domain/calendar";

import { native, ok } from "./calendar-native";
import { resetCalendar, setup, startServer } from "./calendar-page";

const { importOutside } = vi.hoisted(() => ({ importOutside: vi.fn() }));

vi.mock("$shared/ipc/bindings", async () => {
  const { nativeBindings } = await import("./calendar-native");
  const { commands } = nativeBindings();
  return {
    commands: new Proxy(commands, {
      get: (target, key, receiver) =>
        key === "calendarImportOutside" ? importOutside : Reflect.get(target, key, receiver),
    }),
  };
});
vi.mock("$domain/resources", async () => (await import("./calendar-native")).resources);
vi.mock("$domain/tabs", async () => (await import("./calendar-native")).profileTabs);

const file = {
  kind: "file" as const,
  name: "trip.ics",
  total: 3,
  events: [
    { title: "Flight out", date: "2027-01-05" },
    { title: "", date: "2027-01-06" },
  ],
};

beforeEach(() => {
  startServer();
  native.server.calendars.push({
    id: "home",
    account_id: "acc",
    url: "u3",
    name: "Home",
    color: "#33aa66",
    read_only: false,
    visible: true,
  });
  importOutside.mockResolvedValue(ok({ added: 3, skipped: 0 }));
});
afterEach(resetCalendar);

test("the file's events are listed and imported into the chosen calendar only on a yes", async () => {
  calendarIncoming.request(file);
  const screen = await setup();

  await expect.element(screen.getByText("Flight out")).toBeVisible();
  await expect.element(screen.getByText(m.calendar_untitled())).toBeVisible();
  await expect.element(screen.getByText(m.calendar_incoming_more({ count: 1 }))).toBeVisible();
  expect(calendarIncoming.pending()).toBeNull();

  await screen.getByRole("button", { name: m.calendar_incoming_calendar() }).click();
  await screen.getByRole("option", { name: "Home" }).click();
  expect(importOutside).not.toHaveBeenCalled();

  await screen.getByRole("button", { name: m.calendar_incoming_add() }).click();
  await expect
    .element(screen.getByText(m.calendar_imported({ added: 3, skipped: 0 })))
    .toBeVisible();
  expect(importOutside).toHaveBeenCalledTimes(1);
  expect(importOutside).toHaveBeenCalledWith("home");
});

test("Cancel writes nothing", async () => {
  calendarIncoming.request(file);
  const screen = await setup();

  await screen.getByRole("button", { name: m.calendar_cancel() }).click();

  await expect.element(screen.getByText("Flight out")).not.toBeInTheDocument();
  expect(importOutside).not.toHaveBeenCalled();
});
