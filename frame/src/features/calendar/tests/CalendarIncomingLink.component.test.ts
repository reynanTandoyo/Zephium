// A webcal link from outside opens the subscribe form with its address filled in (T-1542).
import { afterEach, beforeEach, expect, test, vi } from "vitest";

import "$styles/global.css";
import * as m from "$shared/i18n/messages";
import { calendarIncoming } from "$domain/calendar";

import { resetCalendar, setup, startServer } from "./calendar-page";

// The subscription spy sits beside the shared native stand-ins: a call to
// calendarAddSubscription must fail this test.
const { subscribe } = vi.hoisted(() => ({ subscribe: vi.fn() }));

vi.mock("$shared/ipc/bindings", async () => {
  const { nativeBindings } = await import("./calendar-native");
  const { commands } = nativeBindings();
  return {
    commands: new Proxy(commands, {
      get: (target, key, receiver) =>
        key === "calendarAddSubscription" ? subscribe : Reflect.get(target, key, receiver),
    }),
  };
});
vi.mock("$domain/resources", async () => (await import("./calendar-native")).resources);
vi.mock("$domain/tabs", async () => (await import("./calendar-native")).profileTabs);

beforeEach(startServer);
afterEach(resetCalendar);

test("a webcal link opens the subscribe form with its address filled in, and nothing is subscribed", async () => {
  calendarIncoming.request({ kind: "subscribe", url: "webcal://example.com/a.ics" });
  const screen = await setup();

  await expect
    .element(screen.getByLabelText(m.calendar_field_feed()))
    .toHaveValue("webcal://example.com/a.ics");
  expect(calendarIncoming.pending()).toBeNull();
  expect(subscribe).not.toHaveBeenCalled();
});

test("the same webcal link opens the form again after it was closed", async () => {
  const link = { kind: "subscribe", url: "webcal://example.com/a.ics" } as const;
  calendarIncoming.request(link);
  const screen = await setup();
  const field = screen.getByLabelText(m.calendar_field_feed());
  await expect.element(field).toHaveValue(link.url);
  await screen.getByRole("button", { name: m.calendar_cancel(), exact: true }).click();
  await expect.element(field).not.toBeInTheDocument();

  calendarIncoming.request(link);
  await expect.element(field).toHaveValue(link.url);
  expect(subscribe).not.toHaveBeenCalled();
});
