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

function expectSameRect(a: Box, b: Box, what: string): void {
  expect(Math.abs(a.x - b.x), `${what} x`).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.y - b.y), `${what} y`).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.width - b.width), `${what} width`).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.height - b.height), `${what} height`).toBeLessThanOrEqual(0.5);
}

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** The page as a 1400 px window shows it (1100 px beside the browser's
 *  sidebar) or as a 900 px window does (the page across the whole width). */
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
  const column = () => host.querySelector<HTMLElement>(".panel-column")!;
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

/** Every rectangle the grid and the panel column are made of. A press may
 *  scroll the hours, so day columns are measured in the scrolled content. */
function frame(host: HTMLElement): Box[] {
  const scrolled = host.querySelector<HTMLElement>(".scroll")?.scrollTop ?? 0;
  const days = Array.from(host.querySelectorAll(".column")).map((day) => {
    const box = rect(day);
    return { ...box, y: box.y + scrolled };
  });
  return [
    ...days,
    ...[
      host.querySelector(".main")!,
      host.querySelector(".sidebar")!,
      host.querySelector(".panel-column")!,
    ].map(rect),
  ];
}

function expectSameFrame(before: Box[], after: Box[], when: string): void {
  expect(after.length, when).toBe(before.length);
  before.forEach((box, index) => expectSameRect(box, after[index]!, `${when} #${index}`));
}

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

describe("Calendar side panel column (T-521)", () => {
  for (const size of SIZES) {
    it(`keeps every day column when the editor and the details open and close (${size.viewport} px)`, async () => {
      const { host, screen, column, columns } = await mountWeek(size);
      const closed = frame(host);
      const background = getComputedStyle(column()).backgroundColor;

      // All seven days sit inside the grid, left of the reserved column.
      const main = rect(host.querySelector(".main")!);
      const reserved = rect(column());
      expect(reserved.width).toBeCloseTo(320, 0);
      for (const day of columns) {
        const box = rect(day);
        expect(box.width).toBeGreaterThan(0);
        expect(box.x + box.width).toBeLessThanOrEqual(main.x + main.width + 0.5);
        expect(box.x + box.width).toBeLessThanOrEqual(reserved.x + 0.5);
      }
      // The column holds a calm hint while nothing is open.
      expect(column().textContent).toContain(m.calendar_panel_idle());

      // A press on the last-but-one day opens New event: the far days stay
      // reachable because the grid never sits under the panel.
      const friday = columns[5]!;
      const fridayBox = rect(friday);
      await page.elementLocator(friday).click({ position: { x: fridayBox.width / 2, y: 480 } });
      await nextFrame();
      expectSameFrame(closed, frame(host), "editor, first frame");
      await expect.element(editorForm(screen)).toBeVisible();
      expectSameFrame(closed, frame(host), "editor open");
      expect(getComputedStyle(column()).backgroundColor).toBe(background);
      expect(column().querySelector("aside.panel")).not.toBeNull();
      expect(column().textContent).not.toContain(m.calendar_panel_idle());

      // Another day can still be pressed while the editor is open.
      const sunday = columns[6]!;
      const sundayBox = rect(sunday);
      await page.elementLocator(sunday).click({ position: { x: sundayBox.width / 2, y: 576 } });
      await expect
        .element(screen.getByLabelText(m.calendar_field_start_time()))
        .toHaveValue("12:00");
      expectSameFrame(closed, frame(host), "editor moved to Sunday");

      await userEvent.keyboard("{Escape}");
      await expect.element(editorForm(screen)).not.toBeInTheDocument();
      expectSameFrame(closed, frame(host), "editor closed");
      expect(column().textContent).toContain(m.calendar_panel_idle());

      // The details of an event take the same column.
      await page.elementLocator(eventButton(host)!).click();
      await nextFrame();
      expectSameFrame(closed, frame(host), "details, first frame");
      await vi.waitFor(() => expect(column().querySelector("aside.panel")).not.toBeNull());
      expectSameFrame(closed, frame(host), "details open");
      expect(getComputedStyle(column()).backgroundColor).toBe(background);

      await userEvent.keyboard("{Escape}");
      await vi.waitFor(() => expect(column().querySelector("aside.panel")).toBeNull());
      expectSameFrame(closed, frame(host), "details closed");

      screen.unmount();
    });
  }

  it("opens and closes New event from the keyboard without moving the grid", async () => {
    const { host, screen } = await mountWeek();
    const closed = frame(host);
    const trigger = screen.getByRole("button", { name: m.calendar_new_event() });
    await expect.element(trigger).toBeEnabled();
    (trigger.element() as HTMLElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.element(editorForm(screen)).toBeVisible();
    expectSameFrame(closed, frame(host), "keyboard open");

    await userEvent.keyboard("{Escape}");
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    await vi.waitFor(() => expect(document.activeElement).toBe(trigger.element()));
    expectSameFrame(closed, frame(host), "keyboard close");

    screen.unmount();
  });

  it("fits the hint and keeps the frame in de and ru, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        for (const size of SIZES) {
          const { host, screen, column, columns } = await mountWeek(size);
          const closed = frame(host);
          const background = getComputedStyle(column()).backgroundColor;

          const hint = column().querySelector<HTMLElement>(".panel-rest p")!;
          expect(hint.textContent).toBe(m.calendar_panel_idle());
          expect(hint.scrollWidth, `${lang} hint overflows`).toBeLessThanOrEqual(
            hint.clientWidth + 1,
          );
          const hintBox = rect(hint);
          const reserved = rect(column());
          expect(hintBox.x).toBeGreaterThanOrEqual(reserved.x - 0.5);
          expect(hintBox.x + hintBox.width).toBeLessThanOrEqual(reserved.x + reserved.width + 0.5);

          const day = columns[5]!;
          await page.elementLocator(day).click({ position: { x: rect(day).width / 2, y: 480 } });
          await expect.element(editorForm(screen)).toBeVisible();
          expectSameFrame(closed, frame(host), `${theme} ${lang} ${size.viewport} open`);
          expect(getComputedStyle(column()).backgroundColor).toBe(background);

          await userEvent.keyboard("{Escape}");
          await expect.element(editorForm(screen)).not.toBeInTheDocument();
          expectSameFrame(closed, frame(host), `${theme} ${lang} ${size.viewport} closed`);

          screen.unmount();
          host.remove();
        }
      }
    }
  });

  it("keeps the column for the accounts panel when no account exists", async () => {
    native.withAccounts = false;
    const { host, screen, column } = await mount();
    await vi.waitFor(() => expect(host.querySelector(".view button")).not.toBeNull());
    const open = page.elementLocator(host.querySelector<HTMLElement>(".view button")!);
    await expect.element(open).toHaveTextContent(m.calendar_accounts());
    // No event can be chosen yet, so the column stays quiet.
    expect(column().textContent?.trim()).toBe("");
    const main = rect(host.querySelector(".main")!);
    const reserved = rect(column());

    await open.click();
    await vi.waitFor(() => expect(column().querySelector("aside.panel")).not.toBeNull());
    expectSameRect(main, rect(host.querySelector(".main")!), "main with accounts open");
    expectSameRect(reserved, rect(column()), "column with accounts open");

    await userEvent.keyboard("{Escape}");
    await vi.waitFor(() => expect(column().querySelector("aside.panel")).toBeNull());
    expectSameRect(main, rect(host.querySelector(".main")!), "main with accounts closed");
    expectSameRect(reserved, rect(column()), "column with accounts closed");

    screen.unmount();
  });
});
