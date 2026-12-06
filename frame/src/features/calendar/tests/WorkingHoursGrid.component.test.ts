import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { place, type PlacedEvent } from "$domain/calendar";
import TimeGrid from "../components/TimeGrid.svelte";

const native = vi.hoisted(() => ({ prefs: null as unknown as PreferenceFixture }));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.prefs = new PreferenceFixture();
  return { preferences: native.prefs };
});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

function rect(el: Element): Box {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

function expectSameRect(a: Box, b: Box): void {
  expect(Math.abs(a.x - b.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.y - b.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.width - b.width)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.height - b.height)).toBeLessThanOrEqual(0.5);
}

/** The Monday to Sunday of 8 to 14 June 2026. */
const week = Array.from({ length: 7 }, (_, index) => new Date(2026, 5, 8 + index, 12));

// Wednesday 10 June, 16:05 to 17:30.
const meeting: CalendarOccurrenceV1 = {
  calendar_id: "work",
  uid: "meeting",
  recurrence_id: null,
  summary: "Planning",
  description: "",
  location: "",
  start: "2026-06-10T16:05:00",
  end: "2026-06-10T17:30:00",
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
};

const events: PlacedEvent[] = [place(meeting)].filter((event): event is PlacedEvent => !!event);

async function mount(days: Date[] = week, width = 900) {
  await page.viewport(1200, 900);
  const host = document.createElement("div");
  host.style.width = `${width}px`;
  host.style.height = "640px";
  document.body.append(host);
  const screen = await render(TimeGrid, {
    target: host,
    props: {
      days,
      events,
      writable: true,
      selected: null,
      onselect: () => {},
      oncreate: () => {},
      onmove: () => {},
    },
  });
  await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(days.length));
  const columns = () => [...host.querySelectorAll<HTMLElement>(".column")];
  const shades = () => [...host.querySelectorAll<HTMLElement>(".column > .free")];
  const scroller = () => host.querySelector<HTMLElement>(".scroll")!;
  return { host, screen, columns, shades, scroller };
}

/** A CSS colour as RGB numbers, read through a canvas so any colour syntax works. */
function rgbOf(css: string): [number, number, number] {
  const context = document.createElement("canvas").getContext("2d")!;
  context.fillStyle = "#000";
  context.fillStyle = css;
  context.fillRect(0, 0, 1, 1);
  const [r, g, b] = context.getImageData(0, 0, 1, 1).data;
  return [r!, g!, b!];
}

function luminance([r, g, b]: [number, number, number]): number {
  const [R, G, B] = [r, g, b].map((channel) => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * R! + 0.7152 * G! + 0.0722 * B!;
}

function contrast(a: string, b: string): number {
  const [light, dark] = [luminance(rgbOf(a)), luminance(rgbOf(b))].sort((x, y) => y - x);
  return (light! + 0.05) / (dark! + 0.05);
}

beforeEach(() => {
  native.prefs.reset();
  native.prefs.values["calendar.work_days"] = "1,2,3,4,5";
  native.prefs.values["calendar.work_start"] = "09:00";
  native.prefs.values["calendar.work_end"] = "17:00";
  native.prefs.values["ui.time-format"] = "24h";
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("Calendar day and week grid: working hours", () => {
  it("bands 09:00 to 17:00 on a working day and shades the rest of it", async () => {
    const { screen, shades } = await mount();
    const monday = shades()[0]!;
    // 09:00 is 432px and 17:00 is 816px at 48px an hour: an 8 hour band of 384px.
    // The shade is written inline with a var() colour, so the style attribute is what holds the stops.
    expect(monday.getAttribute("style")).toContain("transparent 432px, transparent 816px");
    expect(getComputedStyle(monday).backgroundImage).toContain("linear-gradient");
    expect(816 - 432).toBe(8 * 48);
    // Saturday and Sunday are shaded all day.
    for (const weekend of [shades()[5]!, shades()[6]!]) {
      expect(weekend.getAttribute("style")).toContain("var(--shade-free)");
      expect(getComputedStyle(weekend).backgroundImage).toBe("none");
      expect(getComputedStyle(weekend).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
    }
    expect(getComputedStyle(monday).backgroundColor).toBe("rgba(0, 0, 0, 0)");
    screen.unmount();
  });

  it("opens at the start of the first working day shown", async () => {
    const { screen, scroller } = await mount();
    // 09:00 is 432px; the grid cannot scroll further than its own height allows.
    const reachable = scroller().scrollHeight - scroller().clientHeight;
    expect(Math.abs(scroller().scrollTop - Math.min(432, reachable))).toBeLessThanOrEqual(1);
    screen.unmount();
  });

  it("opens at 07:00 when the days shown are not working days", async () => {
    const { screen, scroller } = await mount([week[5]!, week[6]!]);
    const reachable = scroller().scrollHeight - scroller().clientHeight;
    // 07:00 is 336px.
    expect(Math.abs(scroller().scrollTop - Math.min(336, reachable))).toBeLessThanOrEqual(1);
    screen.unmount();
  });

  it("keeps columns, hour lines and events where they were when the setting changes", async () => {
    const { screen, host, columns } = await mount();
    const lines = () => [...host.querySelectorAll<HTMLElement>(".line")];
    const eventBoxes = () => [...host.querySelectorAll<HTMLElement>(".column .event")];
    expect(eventBoxes().length).toBeGreaterThan(0);
    const before = {
      columns: columns().map(rect),
      lines: lines().map(rect),
      events: eventBoxes().map(rect),
    };

    native.prefs.values["calendar.work_start"] = "08:00";
    native.prefs.values["calendar.work_days"] = "1,2,3,4,5,6";
    await vi.waitFor(() =>
      expect(
        host.querySelector<HTMLElement>(".column:nth-child(6) > .free")!.getAttribute("style"),
      ).toContain("transparent 384px"),
    );

    columns()
      .map(rect)
      .forEach((after, i) => expectSameRect(before.columns[i]!, after));
    lines()
      .map(rect)
      .forEach((after, i) => expectSameRect(before.lines[i]!, after));
    eventBoxes()
      .map(rect)
      .forEach((after, i) => expectSameRect(before.events[i]!, after));
    screen.unmount();
  });

  it("gives the same column layout with 12 and 24 hour labels", async () => {
    const { screen, columns } = await mount();
    const at24 = columns().map(rect);
    native.prefs.values["ui.time-format"] = "12h";
    await vi.waitFor(() => expect(columns()[0]!.querySelector(".free")).not.toBeNull());
    columns()
      .map(rect)
      .forEach((after, i) => expectSameRect(at24[i]!, after));
    screen.unmount();
  });

  it("keeps event text readable on its background in dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      const { host, screen } = await mount();
      const box = host.querySelector<HTMLElement>(".column .event")!;
      const style = getComputedStyle(box);
      const ratio = contrast(style.color, style.backgroundColor);
      expect(ratio, theme).toBeGreaterThanOrEqual(4.5);
      screen.unmount();
      host.remove();
    }
  });

  it("keeps the shade decorative: no focus, no pointer, hidden from assistive tech", async () => {
    const { screen, shades } = await mount();
    const shade = shades()[0]!;
    expect(shade.getAttribute("aria-hidden")).toBe("true");
    expect(getComputedStyle(shade).pointerEvents).toBe("none");
    shade.focus();
    expect(document.activeElement).not.toBe(shade);
    screen.unmount();
  });

  it("fits German and Russian without horizontal overflow, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const { host, screen, columns } = await mount(week, 420);
        const hostBox = rect(host);
        const last = rect(columns()[6]!);
        expect(last.x + last.width).toBeLessThanOrEqual(hostBox.x + hostBox.width + 0.5);
        expect(host.scrollWidth).toBeLessThanOrEqual(host.clientWidth + 1);
        screen.unmount();
        host.remove();
      }
    }
  });
});
