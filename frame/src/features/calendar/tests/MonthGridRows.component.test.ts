import "$styles/global.css";
import { afterEach, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import { place, type PlacedEvent } from "$domain/calendar";
import MonthGrid from "../components/MonthGrid.svelte";

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  return { preferences: new PreferenceFixture() };
});
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

afterEach(() => {
  document.body.innerHTML = "";
});

const days = Array.from({ length: 28 }, (_, index) => new Date(2026, 5, 1 + index));

/** `count` events of an hour each on 10 June, a Wednesday. */
function events(count: number): PlacedEvent[] {
  return Array.from({ length: count }, (_, index) => {
    const hour = String(8 + index).padStart(2, "0");
    return place({
      calendar: "c",
      uid: `event-${index}`,
      summary: `Event ${index + 1}`,
      start: `2026-06-10T${hour}:00:00`,
      end: `2026-06-10T${hour}:30:00`,
      all_day: false,
      color: "#336699",
    } as unknown as CalendarOccurrenceV1);
  }).filter((event): event is PlacedEvent => !!event);
}

async function mount(height: number, count: number) {
  await page.viewport(1200, 1000);
  const host = document.createElement("div");
  host.style.width = "900px";
  host.style.height = `${height}px`;
  document.body.append(host);
  await render(MonthGrid, {
    target: host,
    props: {
      days,
      month: new Date(2026, 5, 1),
      events: events(count),
      writable: false,
      selected: null,
      onselect: () => {},
      oncreate: () => {},
      onmove: () => {},
      onopenday: () => {},
    },
  });
  return {
    host,
    bars: () => [...host.querySelectorAll<HTMLElement>(".bar")],
    more: () => host.querySelector<HTMLElement>(".more")?.textContent.trim() ?? null,
  };
}

it("shows every event of a day that has room for them (T-1201)", async () => {
  // Four weeks in 800 px: about 190 px each, room for eight bars.
  const grid = await mount(800, 6);
  await vi.waitFor(() => expect(grid.bars().length).toBe(6));
  expect(grid.more()).toBeNull();
});

it("gives the last row to the count when a day is full", async () => {
  // About 90 px each: three rows, so two bars and the count.
  const grid = await mount(400, 6);
  await vi.waitFor(() => expect(grid.bars().length).toBe(2));
  expect(grid.more()).toBe("4 more");
  const count = grid.host.querySelector(".more")!.getBoundingClientRect();
  for (const bar of grid.bars())
    expect(bar.getBoundingClientRect().bottom).toBeLessThanOrEqual(count.top + 0.5);
});

it("follows the height of the window", async () => {
  const grid = await mount(400, 4);
  await vi.waitFor(() => expect(grid.more()).toBe("2 more"));
  grid.host.style.height = "800px";
  await vi.waitFor(() => expect(grid.bars().length).toBe(4));
  expect(grid.more()).toBeNull();
});

it("keeps the text of a past event readable: the fill fades, not the words (T-1200)", async () => {
  const past = place({
    calendar: "c",
    uid: "past",
    summary: "Trip",
    start: "2020-06-10",
    end: "2020-06-11",
    all_day: true,
    color: "#facc15",
  } as unknown as CalendarOccurrenceV1)!;
  await render(MonthGrid, {
    props: {
      days: Array.from({ length: 7 }, (_, index) => new Date(2020, 5, 8 + index)),
      month: new Date(2020, 5, 1),
      events: [past],
      writable: false,
      selected: null,
      onselect: () => {},
      oncreate: () => {},
      onmove: () => {},
      onopenday: () => {},
    },
  });
  const bar = document.querySelector<HTMLElement>(".bar")!;
  const text = getComputedStyle(document.querySelector(".month")!).color;
  expect(getComputedStyle(bar).opacity).toBe("1");
  expect(getComputedStyle(bar).color).toBe(text);
  expect(getComputedStyle(bar).backgroundColor).not.toBe("rgb(250, 204, 21)");
});
