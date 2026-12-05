import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarOccurrenceV1, CalendarV1 } from "$shared/ipc/bindings";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { calendar, dayKey } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";

const native = vi.hoisted(() => ({ prefs: null as unknown as PreferenceFixture }));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.prefs = new PreferenceFixture();
  return { preferences: native.prefs };
});

const accounts: CalendarAccountV1[] = [
  {
    id: "acc-1",
    name: "Work",
    kind: "caldav",
    server_url: "https://cal.example.com/dav",
    username: "me@example.com",
  },
];

const calendars: CalendarV1[] = [
  {
    id: "work",
    account_id: "acc-1",
    url: "https://cal.example.com/dav/work/",
    name: "Work",
    color: "#3b82f6",
    visible: true,
    read_only: false,
  },
];

// Wednesday 10 June 2026, 16:05 to 17:30.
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

const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(accounts),
    calendarCalendars: async () => ok(calendars),
    calendarEvents: async () => ok({ occurrences: [meeting], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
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

async function mount() {
  await page.viewport(1400, 900);
  const host = document.createElement("div");
  host.style.width = "1100px";
  host.style.height = "720px";
  document.body.append(host);
  const screen = await render(CalendarPage, { target: host });
  await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(7));
  return { host, screen };
}

const hourLabels = (host: Element) =>
  Array.from(host.querySelectorAll<HTMLElement>(".hour-label")).map((label) =>
    label.textContent!.trim(),
  );
const gutter = (host: Element) => host.querySelector<HTMLElement>(".gutter.hours")!;
const meetingBlock = (host: Element) =>
  host.querySelector<HTMLElement>('.event[aria-label^="Planning"]');

beforeEach(() => {
  native.prefs.reset();
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 5, 10));
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  calendar.dispose();
  document.body.innerHTML = "";
});

describe("Calendar time format", () => {
  it("writes hours and event times in 12 or 24 hour and keeps the gutter width", async () => {
    native.prefs.values["ui.time-format"] = "12h";
    const { host, screen } = await mount();
    await vi.waitFor(() => expect(meetingBlock(host)).not.toBeNull());
    const width = rect(gutter(host)).width;

    expect(hourLabels(host)[4]).toMatch(/^4\sAM$/u);
    expect(hourLabels(host)[16]).toMatch(/^4\sPM$/u);
    // A range carries the day period once: "4:05 – 5:30 PM".
    expect(meetingBlock(host)!.getAttribute("aria-label")).toMatch(/4:05\s?–\s?5:30\sPM/u);
    expect(meetingBlock(host)!.querySelector(".time")!.textContent).toMatch(/^4:05\sPM$/u);

    // The setting changes while the page is open: it follows at once.
    native.prefs.values["ui.time-format"] = "24h";
    await vi.waitFor(() => expect(hourLabels(host)[4]).toBe("04:00"));
    expect(hourLabels(host)[16]).toBe("16:00");
    expect(meetingBlock(host)!.querySelector(".time")!.textContent).toBe("16:05");
    expect(meetingBlock(host)!.getAttribute("aria-label")).toMatch(/16:05/u);
    expect(meetingBlock(host)!.getAttribute("aria-label")).not.toMatch(/PM/u);
    expect(rect(gutter(host)).width).toBeCloseTo(width, 1);

    native.prefs.values["ui.time-format"] = "system";
    await vi.waitFor(() => expect(hourLabels(host)[4]).toMatch(/^4\sAM$/u));
    expect(rect(gutter(host)).width).toBeCloseTo(width, 1);

    // Every label stays inside the gutter.
    const box = rect(gutter(host));
    for (const label of host.querySelectorAll<HTMLElement>(".hour-label")) {
      const part = rect(label);
      expect(part.x).toBeGreaterThanOrEqual(box.x - 0.5);
      expect(part.x + part.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
    }
    screen.unmount();
  });

  it("starts the week on the day chosen in Settings", async () => {
    native.prefs.values["ui.week-start"] = "monday";
    const { host, screen } = await mount();
    const first = () => host.querySelector<HTMLElement>(".column")!.dataset.day;
    expect(first()).toBe(dayKey(new Date(2026, 5, 8)));

    native.prefs.values["ui.week-start"] = "sunday";
    await vi.waitFor(() => expect(first()).toBe(dayKey(new Date(2026, 5, 7))));

    native.prefs.values["ui.week-start"] = "saturday";
    await vi.waitFor(() => expect(first()).toBe(dayKey(new Date(2026, 5, 6))));
    // The week still holds the anchored day.
    const days = Array.from(host.querySelectorAll<HTMLElement>(".column")).map(
      (column) => column.dataset.day,
    );
    expect(days).toContain(dayKey(new Date(2026, 5, 10)));
    screen.unmount();
  });

  it("keeps hour labels inside a fixed gutter in de and ru, dark and light", async () => {
    let width: number | null = null;
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        for (const format of ["system", "12h", "24h"] as const) {
          native.prefs.values["ui.time-format"] = format;
          const { host, screen } = await mount();
          const box = rect(gutter(host));
          width ??= box.width;
          expect(box.width).toBeCloseTo(width, 1);
          for (const label of host.querySelectorAll<HTMLElement>(".hour-label")) {
            const part = rect(label);
            expect(part.x).toBeGreaterThanOrEqual(box.x - 0.5);
            expect(part.x + part.width).toBeLessThanOrEqual(box.x + box.width + 0.5);
          }
          if (format === "24h") expect(hourLabels(host)[16]).toBe("16:00");
          screen.unmount();
          host.remove();
        }
      }
    }
  });

  it("keeps the chosen week start when the view is switched by keyboard", async () => {
    native.prefs.values["ui.week-start"] = "monday";
    const { host, screen } = await mount();
    const heading = host.querySelector<HTMLElement>("h1, h2")!;
    heading.setAttribute("tabindex", "-1");
    heading.focus();

    await userEvent.keyboard("d");
    await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(1));
    await userEvent.keyboard("w");
    await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(7));
    expect(host.querySelector<HTMLElement>(".column")!.dataset.day).toBe(
      dayKey(new Date(2026, 5, 8)),
    );
    screen.unmount();
  });
});
