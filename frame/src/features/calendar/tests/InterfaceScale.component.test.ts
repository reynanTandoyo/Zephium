import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { fonts, theme } from "$domain/appearance";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { audit, worse, type Audit } from "$shared/testing/scale-audit";
import CalendarPage from "../components/CalendarPage.svelte";

// Calendar at every interface size from 12 to 18: the week, month and agenda
// views and the event editor clip, overlap and spill nothing the default size
// does not. The time grid's half-hour block (24px) has to hold a title.
const { occurrence } = vi.hoisted(() => {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  const day = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
  return {
    occurrence: (uid: string, summary: string, start: string, end: string) => ({
      calendar_id: "work",
      uid,
      recurrence_id: null,
      summary,
      description: "",
      location: "",
      start: `${day}T${start}`,
      end: `${day}T${end}`,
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
    }),
  };
});

// These tests drive the full editor; quick add (T-719) has its own test.
vi.mock("$domain/preferences", async (importOriginal) => {
  const real = await importOriginal<typeof import("$domain/preferences")>();
  const value: typeof real.preferences.value = (key) =>
    key === "calendar.quick_create" ? "false" : real.preferences.value(key);
  return { ...real, preferences: { ...real.preferences, value } };
});

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$domain/resources", () => ({
  taskSession: () => ({ create: async () => "task" }),
  findLinkedTask: async () => ({ ok: true, id: null }),
}));
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000701", name: "Alex", kind: "default" }) },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const reply = <T>(data: T) => ({ status: "ok" as const, data });
  return mockBindings({
    calendarAccounts: async () =>
      reply([
        {
          id: "acc",
          kind: "caldav",
          name: "Work",
          server_url: "https://cal.example.com",
          username: "me",
        },
      ]),
    calendarCalendars: async () =>
      reply([
        {
          id: "work",
          account_id: "acc",
          url: "u1",
          name: "Work",
          color: "#3366ff",
          read_only: false,
          visible: true,
        },
      ]),
    calendarEvents: async () =>
      reply({
        occurrences: [
          occurrence("a", "Standup", "09:00:00", "09:30:00"),
          occurrence("b", "Customer call with a long title", "10:00:00", "11:00:00"),
          occurrence("c", "Weekly sync", "14:00:00", "15:00:00"),
        ],
        truncated: false,
      }),
    calendarSetVisible: async () => reply(null),
    calendarSync: async () => reply({ outcomes: [] }),
    calendarTakeOpenRequest: async () => reply(null),
    runCommand: async () => ({ accepted: true, operation_id: null }),
  } as never);
});

const settle = (ms = 150) => new Promise((done) => setTimeout(done, ms));

afterEach(async () => {
  document.documentElement.dir = "ltr";
  await applyLanguage("en");
});

async function look(font: string, size: string, locale: string, rtl: boolean) {
  await applyLanguage(locale);
  document.documentElement.dir = rtl ? "rtl" : "ltr";
  await fonts.loadFont(fonts.canonicalFont(font));
  theme.applyCustomization({
    theme: "zephium",
    custom: "",
    level: "50",
    contrast: false,
    font,
    fontSize: size,
    codeFont: "system",
  });
  await settle(60);
}

const press = (name: string) =>
  [...document.querySelectorAll<HTMLElement>("button")]
    .find((button) =>
      (button.getAttribute("aria-label") ?? button.textContent ?? "").includes(name),
    )
    ?.click();

const combos: [locale: string, font: string, rtl: boolean, sizes: readonly string[]][] = [
  ["en", "system", false, fonts.FONT_SIZES],
  ["ru", "system", false, fonts.FONT_SIZES],
  ["de", "system", true, fonts.FONT_SIZES],
  ["de", "lexend", false, ["12", "18"]],
];

test("Calendar holds at every interface size", async () => {
  const report: Record<string, Audit> = {};
  for (const [locale, font, rtl, sizes] of combos) {
    for (const size of ["13", ...sizes.filter((entry) => entry !== "13")]) {
      await page.viewport(1100, 800);
      await look(font, size, locale, rtl);
      const tag = `${locale}${rtl ? "-rtl" : ""}/${font}/${size}`;
      const screen = await render(CalendarPage);
      screen.container.style.cssText = "inline-size:1080px;block-size:780px";
      await settle(400);
      report[`week ${tag}`] = audit(screen.container);
      for (const view of [m.calendar_view_month(), m.calendar_view_agenda()]) {
        press(view);
        await settle(250);
        report[`${view} ${tag}`] = audit(screen.container);
      }
      press(m.calendar_new_event());
      await settle(300);
      report[`editor ${tag}`] = audit(document.body);
      await screen.unmount();
    }
  }
  const broken: string[] = [];
  for (const [key, value] of Object.entries(report)) {
    if (key.endsWith("/13")) continue;
    const fresh = worse(report[key.slice(0, key.lastIndexOf("/")) + "/13"]!, value);
    if (fresh.length) broken.push(`${key}\n   ${fresh.slice(0, 6).join("\n   ")}`);
  }
  expect(broken).toEqual([]);
}, 900000);
