import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type { CalendarAccountV1, CalendarOccurrenceV1 } from "$shared/ipc/bindings";
import { preferences } from "$domain/preferences";
import TimePanel from "../components/TimePanel.svelte";

const native = vi.hoisted(() => ({
  profile: "00000000000000000000000901",
  settings: {} as Record<string, string>,
}));

const local = (minutes: number) => {
  const date = new Date(Date.now() + minutes * 60_000);
  const part = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${part(date.getMonth() + 1)}-${part(date.getDate())}T${part(date.getHours())}:${part(date.getMinutes())}:00`;
};

const event = (patch: Partial<CalendarOccurrenceV1>): CalendarOccurrenceV1 => ({
  calendar_id: "work",
  uid: "u",
  recurrence_id: null,
  summary: "",
  description: "",
  location: "",
  start: local(120),
  end: local(180),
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
  ...patch,
});

const review = event({
  uid: "review",
  summary: "Design review",
  start: local(5),
  end: local(35),
});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: async (key: string) => native.settings[key] ?? null,
    timeCall: async () => ({
      kind: "report" as const,
      buckets: Array.from({ length: 24 }, () => ({ browse: 0, work: 0 })),
      previous: { browse: 0, work: 0 },
      sites: [],
    }),
    calendarAccounts: async () => ({
      status: "ok" as const,
      data: [{ id: "acc" }] as CalendarAccountV1[],
    }),
    calendarEvents: async () => ({
      status: "ok" as const,
      data: { occurrences: [review], truncated: false },
    }),
    runCommand: vi.fn(async () => ({ accepted: true, operation_id: null })),
    browserOpenUrl: vi.fn(),
  });
});

vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: native.profile, name: "Alex", kind: "default" }) },
}));

afterEach(() => {
  preferences.dispose();
  native.settings = {};
});

test("today's events show while time tracking is off", async () => {
  native.settings = { "time.track": "false" };
  await preferences.init();
  const screen = await render(TimePanel, {
    profile: native.profile,
    span: "day",
    onopen: () => {},
  });

  await expect.element(screen.getByText("Time is off")).toBeVisible();
  await expect
    .element(screen.getByRole("button", { name: "Open Design review in Calendar" }))
    .toBeVisible();
});

test("a private window shows no events", async () => {
  native.settings = {};
  await preferences.init();
  const screen = await render(TimePanel, {
    profile: native.profile,
    span: "day",
    privateWindow: true,
    onopen: () => {},
  });

  await expect.element(screen.getByText("Private windows keep no time")).toBeVisible();
  await expect.element(screen.getByText(/Today.s events/u)).not.toBeInTheDocument();
});

test("no events when Calendar is switched off", async () => {
  native.settings = { "time.track": "false", "calendar.enabled": "false" };
  await preferences.init();
  const screen = await render(TimePanel, {
    profile: native.profile,
    span: "day",
    onopen: () => {},
  });

  await expect.element(screen.getByText("Time is off")).toBeVisible();
  await expect.element(screen.getByText(/Today.s events/u)).not.toBeInTheDocument();
});
