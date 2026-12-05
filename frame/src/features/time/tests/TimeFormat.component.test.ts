import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { eventOpen } from "$domain/calendar-link";
import TodayEvents from "../components/TodayEvents.svelte";

const native = vi.hoisted(() => ({
  prefs: null as unknown as PreferenceFixture,
  events: [] as CalendarOccurrenceV1[],
}));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.prefs = new PreferenceFixture();
  return { preferences: native.prefs };
});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ({
      status: "ok" as const,
      data: [{ id: "acc" }] as CalendarAccountV1[],
    }),
    calendarEvents: async () => ({
      status: "ok" as const,
      data: { occurrences: [...native.events], truncated: false },
    }),
    runCommand: vi.fn(async () => ({ accepted: true, operation_id: null })),
    browserOpenUrl: vi.fn(),
  });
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

const pad = (value: number) => String(value).padStart(2, "0");

/** An event later today, `minutes` from now, on a whole minute. */
function later(minutes: number, uid: string, summary: string): CalendarOccurrenceV1 {
  const at = new Date(Date.now() + minutes * 60_000);
  at.setSeconds(0, 0);
  const end = new Date(at.getTime() + 30 * 60_000);
  const local = (date: Date) =>
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}:00`;
  return {
    calendar_id: "work",
    uid,
    recurrence_id: null,
    summary,
    description: "",
    location: "",
    start: local(at),
    end: local(end),
    all_day: false,
    tzid: null,
    color: "#3366ff",
    status: "confirmed",
    recurring: false,
    read_only: false,
    url: null,
    organizer: null,
    attendees: [],
    reminders: [],
  };
}

const startOf = (event: CalendarOccurrenceV1) => {
  const [, time] = event.start.split("T");
  const [hours, minutes] = time!.split(":").map(Number) as [number, number];
  return { hours, minutes };
};

async function mount(width = 360) {
  await page.viewport(800, 600);
  const host = document.createElement("div");
  host.style.width = `${width}px`;
  document.body.append(host);
  const screen = await render(TodayEvents, { target: host });
  await vi.waitFor(() => expect(host.querySelectorAll(".row").length).toBe(2));
  const whens = () => Array.from(host.querySelectorAll<HTMLElement>(".row .when"));
  return { host, screen, whens };
}

beforeEach(() => {
  native.prefs.reset();
  native.events = [later(15, "a", "Standup"), later(25, "b", "Design review")];
});

afterEach(async () => {
  eventOpen.clear();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("Time & focus time format", () => {
  it("writes today's event times in 12 or 24 hour and keeps the rows in place", async () => {
    const { hours, minutes } = startOf(native.events[0]!);
    native.prefs.values["ui.time-format"] = "24h";
    const { host, screen, whens } = await mount();
    expect(whens()[0]!.textContent).toBe(`${pad(hours)}:${pad(minutes)}`);
    const rows = Array.from(host.querySelectorAll<HTMLElement>(".row"));
    const before = rows.map(rect);

    native.prefs.values["ui.time-format"] = "12h";
    const twelve = new RegExp(`^${hours % 12 || 12}:${pad(minutes)}\\s(AM|PM)$`, "u");
    await vi.waitFor(() => expect(whens()[0]!.textContent).toMatch(twelve));
    rows.map(rect).forEach((after, i) => expectSameRect(before[i]!, after));

    native.prefs.values["ui.time-format"] = "system";
    await vi.waitFor(() => expect(whens()[0]!.textContent).toMatch(twelve));
    rows.map(rect).forEach((after, i) => expectSameRect(before[i]!, after));
    screen.unmount();
  });

  it("fits the time in its row in de and ru, dark and light", async () => {
    const { hours, minutes } = startOf(native.events[0]!);
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const heights: number[] = [];
        for (const format of ["system", "12h", "24h"] as const) {
          native.prefs.values["ui.time-format"] = format;
          const { host, screen, whens } = await mount(260);
          const row = host.querySelector<HTMLElement>(".row")!;
          const box = rect(row);
          heights.push(box.height);
          const when = rect(whens()[0]!);
          expect(when.x + when.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
          expect(whens()[0]!.scrollWidth).toBeLessThanOrEqual(whens()[0]!.clientWidth + 1);
          if (format === "24h")
            expect(whens()[0]!.textContent).toBe(`${pad(hours)}:${pad(minutes)}`);
          screen.unmount();
          host.remove();
        }
        expect(heights[1]).toBeCloseTo(heights[0]!, 1);
        expect(heights[2]).toBeCloseTo(heights[0]!, 1);
      }
    }
  });

  it("keeps the Tab order of the rows", async () => {
    native.prefs.values["ui.time-format"] = "24h";
    const { host, screen } = await mount();
    const rows = Array.from(host.querySelectorAll<HTMLElement>(".row"));
    rows[0]!.focus();
    await userEvent.keyboard("{Tab}");
    expect(document.activeElement).toBe(rows[1]);
    expect(rows[1]!.matches(":focus-visible")).toBe(true);
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(rows[0]);
    screen.unmount();
  });
});
