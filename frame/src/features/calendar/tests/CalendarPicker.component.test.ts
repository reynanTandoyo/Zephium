import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { CalendarAccountV1, CalendarV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { remembered } from "$domain/remembered";
import { calendar, noRecurrence, type EventForm } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";
import EventEditor from "../components/EventEditor.svelte";

const ok = <T>(data: T) => ({ status: "ok" as const, data });

const pageAccounts: CalendarAccountV1[] = [
  {
    id: "a-work",
    kind: "caldav",
    name: "Work",
    server_url: "https://cal.work.example/dav",
    username: "alice@work.example",
  },
  {
    id: "a-home",
    kind: "caldav",
    name: "Home",
    server_url: "https://cal.home.example/dav",
    username: "alice@home.example",
  },
];

const pageCalendar = (id: string, account: string, name: string, readOnly = false): CalendarV1 => ({
  id,
  account_id: account,
  url: `https://cal.example/${id}/`,
  name,
  color: "#3b82f6",
  read_only: readOnly,
  visible: true,
});

const pageCalendars: CalendarV1[] = [
  pageCalendar("work-default", "a-work", "Default"),
  pageCalendar("work-holidays", "a-work", "Public holidays", true),
  pageCalendar("home-default", "a-home", "Default"),
  pageCalendar("home-family", "a-home", "Family"),
];

const create = vi.fn(async (calendarId: string) => ok({ calendar_id: calendarId, uid: "new" }));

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
    calendarAccounts: async () => ok(pageAccounts),
    calendarCalendars: async () => ok(pageCalendars),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
    calendarSetVisible: async () => ok(null),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
    calendarCreateEvent: (calendarId: string) => create(calendarId),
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

const baseForm: EventForm = {
  calendarId: "work-default",
  summary: "Standup",
  location: "",
  description: "",
  allDay: false,
  startDate: "2026-06-10",
  startTime: "09:00",
  endDate: "2026-06-10",
  endTime: "09:30",
  reminder: "",
  moreReminders: [],
  url: "",
  zone: null,
  recurrence: noRecurrence(),
};

const groupedCalendars = [
  { id: "work-default", name: "Default", accountLabel: "alice@work.example", color: "#3b82f6" },
  { id: "work-family", name: "Family", accountLabel: "alice@work.example", color: "#10b981" },
  { id: "home-default", name: "Default", accountLabel: "alice@home.example", color: "#f59e0b" },
  { id: "home-family", name: "Family", accountLabel: "alice@home.example", color: "#ef4444" },
];

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("EventEditor calendar picker", () => {
  it("groups repeated calendar names under account headings with colour dots and saves to the chosen id", async () => {
    const onsave = vi.fn();
    const host = document.createElement("div");
    host.style.width = "320px";
    document.body.append(host);

    const { unmount } = await render(EventEditor, {
      target: host,
      props: {
        initial: baseForm,
        editing: false,
        scope: null,
        calendars: groupedCalendars,
        pending: false,
        fault: null,
        onsave,
        oncancel: vi.fn(),
      },
    });

    const trigger = host.querySelector<HTMLButtonElement>(
      `button.ui-select[aria-label="${m.calendar_field_calendar()}"]`,
    )!;
    const triggerDot = trigger.querySelector<HTMLElement>(".cal-dot")!;
    expect(triggerDot).not.toBeNull();
    expect(triggerDot.style.background).toContain("rgb(59, 130, 246)");

    await userEvent.click(trigger);

    const headings = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-heading"));
    expect(headings.map((h) => h.textContent?.trim())).toEqual([
      "alice@work.example",
      "alice@home.example",
    ]);

    const items = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-item"));
    expect(items.length).toBe(4);
    const secondDefault = items[2]!;
    expect(secondDefault.textContent?.trim()).toBe("Default");
    expect(secondDefault.querySelector<HTMLElement>(".cal-dot")?.style.background).toContain(
      "rgb(245, 158, 11)",
    );

    await userEvent.click(secondDefault);

    const saveBtn = host.querySelector<HTMLButtonElement>('button[type="submit"]')!;
    await userEvent.click(saveBtn);

    expect(onsave).toHaveBeenCalledTimes(1);
    expect(onsave.mock.calls[0]?.[0]).toBe("home-default");

    await unmount();
    host.remove();
  });

  it("keeps stable frame, keyboard navigation, dark/light themes, and long German/Russian names", async () => {
    const longCalendars = [
      {
        id: "de-cal",
        name: "Geschäftlicher Hauptkalender für Projektplanung und Termine",
        accountLabel: "geschaeftlich@unternehmen.example",
        color: "#3b82f6",
      },
      {
        id: "ru-cal",
        name: "Основной рабочий календарь для планирования встреч и задач",
        accountLabel: "rabochiy@organizatsiya.example",
        color: "#f59e0b",
      },
    ];

    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);

        const host = document.createElement("div");
        host.style.position = "fixed";
        host.style.top = "20px";
        host.style.left = "20px";
        host.style.width = "300px";
        const sibling = document.createElement("div");
        sibling.style.position = "fixed";
        sibling.style.top = "20px";
        sibling.style.left = "340px";
        sibling.textContent = "Neighbour";
        document.body.append(host, sibling);

        const onsave = vi.fn();
        const { unmount } = await render(EventEditor, {
          target: host,
          props: {
            initial: { ...baseForm, calendarId: "de-cal" },
            editing: false,
            scope: null,
            calendars: longCalendars,
            pending: false,
            fault: null,
            onsave,
            oncancel: vi.fn(),
          },
        });

        const trigger = host.querySelector<HTMLButtonElement>(
          `button.ui-select[aria-label="${m.calendar_field_calendar()}"]`,
        )!;
        const valueEl = trigger.querySelector<HTMLElement>(".value")!;
        // The repeat fields load apart from the editor; measure once they are in.
        await expect.poll(() => host.querySelector(".load-state")).toBeNull();

        const hostBefore = rect(host);
        const siblingBefore = rect(sibling);

        expect(rect(trigger).width).toBeLessThanOrEqual(rect(host).width + 0.5);
        expect(getComputedStyle(valueEl).textOverflow).toBe("ellipsis");

        trigger.focus();
        expect(document.activeElement).toBe(trigger);
        await userEvent.keyboard("{Enter}");
        expectSameRect(hostBefore, rect(host));
        expectSameRect(siblingBefore, rect(sibling));

        await userEvent.keyboard("{Escape}");
        await expect.poll(() => document.activeElement).toBe(trigger);

        await userEvent.keyboard("{Enter}{ArrowDown}{Enter}");
        await expect.poll(() => document.activeElement).toBe(trigger);

        expectSameRect(hostBefore, rect(host));
        expectSameRect(siblingBefore, rect(sibling));

        await unmount();
        host.remove();
        sibling.remove();
      }
    }
  });
});

describe("CalendarPage default calendar", () => {
  const STORAGE_KEY = "zephium.calendar.last.v1";

  beforeEach(() => {
    remembered.remove(STORAGE_KEY);
    create.mockClear();
    calendar.setView("week");
    calendar.setAnchor(new Date(2026, 5, 10));
  });

  afterEach(() => {
    remembered.remove(STORAGE_KEY);
    calendar.dispose();
  });

  async function mountPage() {
    await page.viewport(1400, 900);
    const host = document.createElement("div");
    host.style.width = "1100px";
    host.style.height = "720px";
    document.body.append(host);
    const screen = await render(CalendarPage, { target: host });
    const newEvent = screen.getByRole("button", { name: m.calendar_new_event() });
    await expect.element(newEvent).toBeEnabled();
    const trigger = () =>
      host.querySelector<HTMLButtonElement>(
        `button.ui-select[aria-label="${m.calendar_field_calendar()}"]`,
      )!;
    async function saveNew(title: string) {
      await newEvent.click();
      await expect
        .element(screen.getByRole("form", { name: m.calendar_new_title() }))
        .toBeVisible();
      await screen.getByLabelText(m.calendar_field_title()).fill(title);
      await screen.getByRole("button", { name: m.calendar_save() }).click();
      await expect
        .element(screen.getByRole("form", { name: m.calendar_new_title() }))
        .not.toBeInTheDocument();
    }
    return { host, screen, newEvent, trigger, saveNew };
  }

  it("starts in the first account's first writable calendar and never offers read-only ones", async () => {
    const { screen, newEvent, trigger, saveNew } = await mountPage();
    await newEvent.click();
    await expect.element(screen.getByRole("form", { name: m.calendar_new_title() })).toBeVisible();
    await userEvent.click(trigger());
    const headings = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-heading"));
    expect(headings.map((h) => h.textContent?.trim())).toEqual([
      "alice@work.example",
      "alice@home.example",
    ]);
    const items = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-item")).map((item) =>
      item.textContent?.trim(),
    );
    expect(items).toEqual(["Default", "Default", "Family"]);
    expect(items).not.toContain("Public holidays");
    await userEvent.keyboard("{Escape}");
    await expect.poll(() => document.activeElement).toBe(trigger());
    await screen.getByRole("button", { name: m.calendar_cancel() }).last().click();

    await saveNew("First");
    expect(create).toHaveBeenCalledTimes(1);
    expect(create.mock.calls[0]?.[0]).toBe("work-default");
    screen.unmount();
  });

  it("remembers the calendar of the last saved event for the next one", async () => {
    const { host, screen, newEvent, trigger, saveNew } = await mountPage();
    await newEvent.click();
    await expect.element(screen.getByRole("form", { name: m.calendar_new_title() })).toBeVisible();
    await screen.getByLabelText(m.calendar_field_title()).fill("Dinner");
    const panel = host.querySelector<HTMLElement>("aside.panel")!;
    const panelBefore = rect(panel);

    // Keyboard only: open the picker, move to Family (third item), choose it.
    trigger().focus();
    await userEvent.keyboard("{Enter}");
    expectSameRect(panelBefore, rect(panel));
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await expect.poll(() => document.activeElement).toBe(trigger());
    expect(trigger().matches(":focus-visible")).toBe(true);
    expect(trigger().textContent).toContain("Family");
    expectSameRect(panelBefore, rect(panel));

    await screen.getByRole("button", { name: m.calendar_save() }).click();
    await expect
      .element(screen.getByRole("form", { name: m.calendar_new_title() }))
      .not.toBeInTheDocument();
    expect(create.mock.calls[0]?.[0]).toBe("home-family");

    // The next new event starts there, also after the page is mounted again.
    await saveNew("Lunch");
    expect(create.mock.calls[1]?.[0]).toBe("home-family");
    screen.unmount();
    host.remove();

    const again = await mountPage();
    await again.saveNew("Breakfast");
    expect(create.mock.calls[2]?.[0]).toBe("home-family");
    again.screen.unmount();
  });

  it("forgets a remembered calendar that is no longer writable", async () => {
    remembered.set(
      STORAGE_KEY,
      JSON.stringify({ lastAccount: "a-work", byAccount: { "a-work": "work-holidays" } }),
    );
    const { screen, saveNew } = await mountPage();
    await saveNew("Holiday party");
    expect(create.mock.calls[0]?.[0]).toBe("work-default");
    screen.unmount();
  });

  it("fits long account headings in de and ru, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);
        const { host, screen, newEvent, trigger } = await mountPage();
        await newEvent.click();
        await expect
          .element(screen.getByRole("form", { name: m.calendar_new_title() }))
          .toBeVisible();
        const panel = host.querySelector<HTMLElement>("aside.panel")!;
        const panelBox = rect(panel);
        const select = trigger();
        expect(rect(select).x + rect(select).width).toBeLessThanOrEqual(
          panelBox.x + panelBox.width + 0.5,
        );
        const value = select.querySelector<HTMLElement>(".value")!;
        expect(
          value.scrollWidth <= value.clientWidth + 1 ||
            getComputedStyle(value).textOverflow === "ellipsis",
        ).toBe(true);
        await userEvent.keyboard("{Escape}");
        screen.unmount();
        host.remove();
      }
    }
  });
});
