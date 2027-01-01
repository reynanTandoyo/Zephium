import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import type { CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import { place } from "$domain/calendar";
import EventDetails from "../components/EventDetails.svelte";

const occurrence = (location: string): CalendarOccurrenceV1 => ({
  calendar_id: "google",
  uid: "hotel",
  recurrence_id: null,
  summary: "Check-in",
  description: "",
  location,
  start: "2027-01-02T15:00:00",
  end: "2027-01-02T16:00:00",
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
});

function showDetails(location: string) {
  const onjoin = vi.fn<(url: string) => void>();
  const screen = render(EventDetails, {
    event: place(occurrence(location))!,
    calendarName: "Personal",
    pending: false,
    fault: null,
    onedit: () => {},
    ondelete: () => {},
    onjoin,
    task: "idle",
    ontask: () => {},
    onclose: () => {},
  });
  return { onjoin, screen };
}

test("clicking an event location opens it in Google Maps (T-1583)", async () => {
  const address = "Hotel Adlon, Unter den Linden 77, 10117 Berlin";
  const { onjoin, screen: pending } = showDetails(address);
  const screen = await pending;
  const button = screen.getByRole("button", { name: address });
  await expect.element(button).toHaveAttribute("title", "Open in Google Maps");
  await button.click();
  expect(onjoin).toHaveBeenCalledWith(
    `https://www.google.com/maps/search/?api=1&query=${encodeURIComponent(address)}`,
  );
});

test("clicking an https location opens that address directly (T-1583)", async () => {
  const url = "https://maps.app.goo.gl/abc123";
  const { onjoin, screen: pending } = showDetails(url);
  const screen = await pending;
  const button = screen.getByRole("button", { name: url });
  await expect.element(button).toHaveAttribute("title", "Open link");
  await button.click();
  expect(onjoin).toHaveBeenCalledWith(url);
});

test("an online-meeting-only location stays plain text (T-1583)", async () => {
  const { screen: pending } = showDetails("Microsoft Teams Meeting");
  const screen = await pending;
  await expect.element(screen.getByText("Microsoft Teams Meeting")).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Microsoft Teams Meeting" }))
    .not.toBeInTheDocument();
});
