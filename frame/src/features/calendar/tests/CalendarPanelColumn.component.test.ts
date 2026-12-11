import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarOccurrenceV1, CalendarV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { calendar } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";

// T-521: the side panel's column is always reserved, so opening or closing
// the details, the editor or the accounts panel never moves the grid.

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

const standup: CalendarOccurrenceV1 = {
  calendar_id: "work",
  uid: "standup",
  recurrence_id: null,
  summary: "Standup",
  description: "",
  location: "",
  start: "2026-06-10T10:00:00",
  end: "2026-06-10T11:00:00",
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

const native = vi.hoisted(() => ({ withAccounts: true }));
const ok = <T>(data: T) => ({ status: "ok" as const, data });

// These tests drive the full editor; quick add (T-719) has its own test.
vi.mock("$domain/preferences", async (importOriginal) => {
  const real = await importOriginal<typeof import("$domain/preferences")>();
  const value: typeof real.preferences.value = (key) =>
    key === "calendar.quick_create" ? "false" : real.preferences.value(key);
  return { ...real, preferences: { ...real.preferences, value } };
});

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(native.withAccounts ? accounts : []),
    calendarCalendars: async () => ok(native.withAccounts ? calendars : []),
    calendarEvents: async () =>
      ok({ occurrences: native.withAccounts ? [standup] : [], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
    calendarCreateEvent: async () => ok({ calendar_id: "work", uid: "new-event" }),
  });
});

function rect(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

const SIZES = [
  { viewport: 1400, host: 1100 },
  { viewport: 900, host: 900 },
] as const;

async function mount(size: (typeof SIZES)[number] = SIZES[0]) {
  await page.viewport(size.viewport, 900);
  const host = document.createElement("div");
  host.style.width = `${size.host}px`;
  host.style.height = "720px";
  document.body.append(host);
  const screen = await render(CalendarPage, { target: host });
  const column = () => host.querySelector<HTMLElement>(".panel-column");
  return { host, screen, column };
}

async function mountWeek(size: (typeof SIZES)[number] = SIZES[0]) {
  const mounted = await mount(size);
  await vi.waitFor(() => expect(mounted.host.querySelectorAll(".column").length).toBe(7));
  await vi.waitFor(() => expect(eventButton(mounted.host)).not.toBeNull());
  const columns = Array.from(mounted.host.querySelectorAll<HTMLElement>(".column"));
  return { ...mounted, columns };
}

const eventButton = (host: Element) =>
  Array.from(host.querySelectorAll<HTMLElement>("button")).find(
    (button) => button.textContent?.includes("Standup") && button.closest(".column"),
  ) ?? null;

const editorForm = (screen: Awaited<ReturnType<typeof mount>>["screen"]) =>
  screen.getByRole("form", { name: m.calendar_new_title() });

beforeEach(() => {
  native.withAccounts = true;
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 5, 10));
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  calendar.dispose();
  document.body.innerHTML = "";
});

describe("Calendar side panel column (T-684)", () => {
  for (const size of SIZES) {
    it(`hides the empty side panel when closed and shows 320px column when open (${size.viewport} px)`, async () => {
      const { host, screen, column, columns } = await mountWeek(size);

      expect(column()).toBeNull();
      const main = rect(host.querySelector(".main")!);
      for (const day of columns) {
        const box = rect(day);
        expect(box.width).toBeGreaterThan(0);
        expect(box.x + box.width).toBeLessThanOrEqual(main.x + main.width + 0.5);
      }

      const friday = columns[5]!;
      const fridayBox = rect(friday);
      await page.elementLocator(friday).click({ position: { x: fridayBox.width / 2, y: 480 } });
      await nextFrame();
      await expect.element(editorForm(screen)).toBeVisible();
      expect(rect(column()!).width).toBeCloseTo(320, 0);
      expect(column()!.querySelector("aside.panel")).not.toBeNull();

      await userEvent.keyboard("{Escape}");
      await expect.element(editorForm(screen)).not.toBeInTheDocument();
      expect(column()).toBeNull();

      await page.elementLocator(eventButton(host)!).click();
      await nextFrame();
      await vi.waitFor(() => expect(column()?.querySelector("aside.panel")).not.toBeNull());
      expect(rect(column()!).width).toBeCloseTo(320, 0);

      await userEvent.keyboard("{Escape}");
      await vi.waitFor(() => expect(column()).toBeNull());

      screen.unmount();
    });
  }

  it("opens and closes New event from the keyboard and returns focus", async () => {
    const { screen, column } = await mountWeek();
    expect(column()).toBeNull();
    const trigger = screen.getByRole("button", { name: m.calendar_new_event() });
    await expect.element(trigger).toBeEnabled();
    (trigger.element() as HTMLElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.element(editorForm(screen)).toBeVisible();
    expect(rect(column()!).width).toBeCloseTo(320, 0);

    await userEvent.keyboard("{Escape}");
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    await vi.waitFor(() => expect(document.activeElement).toBe(trigger.element()));
    expect(column()).toBeNull();

    screen.unmount();
  });

  it("opens the accounts panel when no account exists and hides it on Escape", async () => {
    native.withAccounts = false;
    const { host, screen, column } = await mount();
    await vi.waitFor(() => expect(host.querySelector(".view button")).not.toBeNull());
    const open = page.elementLocator(host.querySelector<HTMLElement>(".view button")!);
    await expect.element(open).toHaveTextContent(m.calendar_accounts());
    expect(column()).toBeNull();

    await open.click();
    await vi.waitFor(() => expect(column()?.querySelector("aside.panel")).not.toBeNull());
    expect(rect(column()!).width).toBeCloseTo(320, 0);

    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => expect(column()).toBeNull());

    screen.unmount();
  });
});
