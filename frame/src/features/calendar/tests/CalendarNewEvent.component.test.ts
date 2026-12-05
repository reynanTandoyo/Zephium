import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { calendar } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";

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

const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(accounts),
    calendarCalendars: async () => ok(calendars),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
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

function expectSameRect(a: Box, b: Box): void {
  expect(Math.abs(a.x - b.x)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.y - b.y)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.width - b.width)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(a.height - b.height)).toBeLessThanOrEqual(0.5);
}

/** Text is fully visible, or cut with an ellipsis inside its own box. */
function expectTextFits(el: HTMLElement): void {
  const fits = el.scrollWidth <= el.clientWidth + 1;
  const ellipsis = getComputedStyle(el).textOverflow === "ellipsis";
  expect(fits || ellipsis, `"${el.textContent?.trim()}" overflows its box`).toBe(true);
}

async function mount(columnCount = 7) {
  await page.viewport(1400, 900);
  const host = document.createElement("div");
  host.style.width = "1100px";
  host.style.height = "720px";
  document.body.append(host);
  const screen = await render(CalendarPage, { target: host });
  await vi.waitFor(() => expect(host.querySelectorAll(".column").length).toBe(columnCount));
  const columns = Array.from(host.querySelectorAll<HTMLElement>(".column"));
  return { host, screen, columns };
}

const editorForm = (screen: Awaited<ReturnType<typeof mount>>["screen"]) =>
  screen.getByRole("form", { name: m.calendar_new_title() });

beforeEach(() => {
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 5, 10));
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  calendar.dispose();
  document.body.innerHTML = "";
});

describe("CalendarPage new event slot updates", () => {
  it("updates day, start and end on later clicks and drags and keeps the typed title", async () => {
    const { host, screen, columns } = await mount();
    const [, col1, , col3, col4] = columns as [
      HTMLElement,
      HTMLElement,
      HTMLElement,
      HTMLElement,
      HTMLElement,
    ];

    // First click: 394 px into a 48 px-per-hour column is 08:12, snapped to 08:15.
    await page.elementLocator(col1).click({ position: { x: 20, y: 394 } });
    await expect.element(editorForm(screen)).toBeVisible();
    const startTime = screen.getByLabelText(m.calendar_field_start_time());
    const endTime = screen.getByLabelText(m.calendar_field_end_time());
    const startDate = screen.getByLabelText(m.calendar_field_start_date());
    const title = screen.getByLabelText(m.calendar_field_title());
    await expect.element(startTime).toHaveValue("08:15");
    await expect.element(endTime).toHaveValue("09:15");
    const firstDay = (startDate.element() as HTMLInputElement).value;

    await title.fill("Design review");

    const sidebar = host.querySelector<HTMLElement>(".sidebar")!;
    const panelEl = host.querySelector<HTMLElement>("aside.panel")!;
    const formEl = editorForm(screen).element();
    const beforeSidebar = rect(sidebar);
    const beforePanel = rect(panelEl);
    const beforeColumn = rect(col1);

    // Second click on another day: 480 px is 10:00.
    await page.elementLocator(col3).click({ position: { x: 20, y: 480 } });
    await expect.element(startTime).toHaveValue("10:00");
    await expect.element(endTime).toHaveValue("11:00");
    await expect.element(title).toHaveValue("Design review");
    const secondDay = (startDate.element() as HTMLInputElement).value;
    expect(secondDay).not.toBe(firstDay);
    // The same editor stays open; only its fields change.
    expect(editorForm(screen).element()).toBe(formEl);
    expectSameRect(beforeSidebar, rect(sidebar));
    expectSameRect(beforePanel, rect(panelEl));
    expectSameRect(beforeColumn, rect(col1));

    // Third update is a drag on yet another day: 14:00 (672 px) to 16:00 (768 px).
    await userEvent.dragAndDrop(page.elementLocator(col4), page.elementLocator(col4), {
      sourcePosition: { x: 20, y: 672 },
      targetPosition: { x: 20, y: 768 },
    });
    await expect.element(startTime).toHaveValue("14:00");
    await expect.element(endTime).toHaveValue("16:00");
    await expect.element(title).toHaveValue("Design review");
    expect((startDate.element() as HTMLInputElement).value).not.toBe(secondDay);
    expectSameRect(beforeSidebar, rect(sidebar));
    expectSameRect(beforePanel, rect(panelEl));

    // Cancel, then a new press opens a fresh editor.
    await screen.getByRole("button", { name: m.calendar_cancel() }).last().click();
    await expect.element(editorForm(screen)).not.toBeInTheDocument();

    await page.elementLocator(col1).click({ position: { x: 20, y: 480 } });
    await expect.element(editorForm(screen)).toBeVisible();
    await expect.element(screen.getByLabelText(m.calendar_field_title())).toHaveValue("");
    await expect.element(screen.getByLabelText(m.calendar_field_start_time())).toHaveValue("10:00");
    expect(
      (screen.getByLabelText(m.calendar_field_start_date()).element() as HTMLInputElement).value,
    ).toBe(firstDay);

    screen.unmount();
  });

  it("is used with the keyboard only and returns focus to New event", async () => {
    const { host, screen } = await mount();
    const trigger = screen.getByRole("button", { name: m.calendar_new_event() });
    await expect.element(trigger).toBeEnabled();
    (trigger.element() as HTMLElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.element(editorForm(screen)).toBeVisible();

    const panelEl = host.querySelector<HTMLElement>("aside.panel")!;
    const title = screen.getByLabelText(m.calendar_field_title());
    await vi.waitFor(() => expect(document.activeElement).toBe(title.element()));
    await userEvent.keyboard("Standup");

    for (const key of ["{Tab}", "{Tab}", "{Shift>}{Tab}{/Shift}"]) {
      await userEvent.keyboard(key);
      const active = document.activeElement as HTMLElement;
      expect(panelEl.contains(active)).toBe(true);
      expect(active.matches(":focus-visible")).toBe(true);
    }
    await expect.element(title).toHaveValue("Standup");

    await userEvent.keyboard("{Escape}");
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    await vi.waitFor(() => expect(document.activeElement).toBe(trigger.element()));

    screen.unmount();
  });

  it("keeps the frame and fits its text in de and ru, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const { host, screen, columns } = await mount();
        const sidebar = host.querySelector<HTMLElement>(".sidebar")!;

        await page.elementLocator(columns[1]!).click({ position: { x: 20, y: 480 } });
        const form = editorForm(screen);
        await expect.element(form).toBeVisible();
        await screen.getByLabelText(m.calendar_field_title()).fill("Planung");

        const panelEl = host.querySelector<HTMLElement>("aside.panel")!;
        const beforePanel = rect(panelEl);
        const beforeSidebar = rect(sidebar);
        const hostBox = rect(host);
        expect(beforePanel.x + beforePanel.width).toBeLessThanOrEqual(
          hostBox.x + hostBox.width + 0.5,
        );

        await page.elementLocator(columns[5]!).click({ position: { x: 20, y: 576 } });
        await expect
          .element(screen.getByLabelText(m.calendar_field_start_time()))
          .toHaveValue("12:00");
        await expect
          .element(screen.getByLabelText(m.calendar_field_title()))
          .toHaveValue("Planung");
        expectSameRect(beforePanel, rect(panelEl));
        expectSameRect(beforeSidebar, rect(sidebar));

        const formEl = form.element() as HTMLElement;
        for (const el of formEl.querySelectorAll<HTMLElement>("h2, button")) {
          expectTextFits(el);
          const box = rect(el);
          expect(box.x + box.width).toBeLessThanOrEqual(beforePanel.x + beforePanel.width + 0.5);
        }

        await userEvent.keyboard("{Escape}");
        await expect.element(form).not.toBeInTheDocument();

        screen.unmount();
        host.remove();
      }
    }
  });
});

/** The placeholder drawn in `column`, if any. */
const ghostIn = (column: Element) => column.querySelector<HTMLElement>(".placeholder");
const ghosts = (host: Element) => host.querySelectorAll(".placeholder");

describe("CalendarPage new event placeholder", () => {
  it("is drawn at the slot, follows the next slot and leaves the grid unmoved", async () => {
    const { host, screen, columns } = await mount();
    const [, col1, , col3] = columns as [HTMLElement, HTMLElement, HTMLElement, HTMLElement];
    const line = col1.querySelectorAll<HTMLElement>(".line")[8]!;
    // Clicks may scroll the hours; measure in the scrolled content's terms.
    const scroller = host.querySelector<HTMLElement>(".scroll")!;
    const gridRect = (el: Element): Box => {
      const box = rect(el);
      return { ...box, y: box.y + scroller.scrollTop };
    };
    // The panel takes its place beside the grid when it opens; the grid
    // with the panel closed is the baseline for after it closes.
    const closed = [col1, col3, line].map(gridRect);
    expect(ghosts(host).length).toBe(0);

    // 394 px snaps to 08:15 (396 px), one hour (48 px) long.
    await page.elementLocator(col1).click({ position: { x: 20, y: 394 } });
    await expect.element(editorForm(screen)).toBeVisible();
    await vi.waitFor(() => expect(ghostIn(col1)).not.toBeNull());
    const ghost = ghostIn(col1)!;
    expect(ghost.getAttribute("aria-hidden")).toBe("true");
    expect(getComputedStyle(ghost).pointerEvents).toBe("none");
    expect(getComputedStyle(ghost).borderTopStyle).toBe("dashed");
    const before = [col1, col3, line].map(gridRect);
    let box = rect(ghost);
    const column = rect(col1);
    expect(box.y - column.y).toBeCloseTo(396, 0);
    expect(box.height).toBeCloseTo(48, 0);
    expect(box.x).toBeGreaterThanOrEqual(column.x);
    expect(box.x + box.width).toBeLessThanOrEqual(column.x + column.width + 0.5);
    // An empty title draws no label.
    expect(ghost.textContent?.trim()).toBe("");
    [col1, col3, line].map(gridRect).forEach((after, i) => expectSameRect(before[i]!, after));

    // The next press moves it to the other day at 10:00.
    await page.elementLocator(col3).click({ position: { x: 20, y: 480 } });
    await vi.waitFor(() => expect(ghostIn(col3)).not.toBeNull());
    expect(ghostIn(col1)).toBeNull();
    box = rect(ghostIn(col3)!);
    expect(box.y - rect(col3).y).toBeCloseTo(480, 0);
    expect(ghosts(host).length).toBe(1);
    [col1, col3, line].map(gridRect).forEach((after, i) => expectSameRect(before[i]!, after));

    // Escape, Cancel and Save each remove it.
    await userEvent.keyboard("{Escape}");
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    expect(ghosts(host).length).toBe(0);

    await page.elementLocator(col1).click({ position: { x: 20, y: 480 } });
    await vi.waitFor(() => expect(ghosts(host).length).toBe(1));
    await screen.getByRole("button", { name: m.calendar_cancel() }).last().click();
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    expect(ghosts(host).length).toBe(0);

    await page.elementLocator(col1).click({ position: { x: 20, y: 480 } });
    await vi.waitFor(() => expect(ghosts(host).length).toBe(1));
    await screen.getByLabelText(m.calendar_field_title()).fill("Saved");
    await screen.getByRole("button", { name: m.calendar_save() }).click();
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    expect(ghosts(host).length).toBe(0);
    [col1, col3, line].map(gridRect).forEach((after, i) => expectSameRect(closed[i]!, after));

    screen.unmount();
  });

  it("is drawn in the day view with a 15 minute snap", async () => {
    calendar.setView("day");
    const { host, screen, columns } = await mount(1);
    const col = columns[0]!;
    // 610 px is 12:42.5, snapped to 12:45 (612 px).
    await page.elementLocator(col).click({ position: { x: 40, y: 610 } });
    await expect.element(editorForm(screen)).toBeVisible();
    await expect.element(screen.getByLabelText(m.calendar_field_start_time())).toHaveValue("12:45");
    await vi.waitFor(() => expect(ghostIn(col)).not.toBeNull());
    expect(rect(ghostIn(col)!).y - rect(col).y).toBeCloseTo(612, 0);
    const before = rect(col);
    await page.elementLocator(col).click({ position: { x: 40, y: 700 } });
    await expect.element(screen.getByLabelText(m.calendar_field_start_time())).toHaveValue("14:30");
    expect(rect(ghostIn(col)!).y - rect(col).y).toBeCloseTo(696, 0);
    expectSameRect(before, rect(col));
    await userEvent.keyboard("{Escape}");
    expect(ghosts(host).length).toBe(0);
    screen.unmount();
  });

  it("stays inside its column in de and ru, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const { host, screen, columns } = await mount();
        const col = columns[2]!;
        await page.elementLocator(col).click({ position: { x: 20, y: 576 } });
        await expect.element(editorForm(screen)).toBeVisible();
        await vi.waitFor(() => expect(ghostIn(col)).not.toBeNull());
        const before = rect(col);
        const box = rect(ghostIn(col)!);
        expect(box.x).toBeGreaterThanOrEqual(before.x);
        expect(box.x + box.width).toBeLessThanOrEqual(before.x + before.width + 0.5);
        expect(box.height).toBeCloseTo(48, 0);
        // The calendar colour shows through its translucent fill.
        expect(getComputedStyle(ghostIn(col)!).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
        await page.elementLocator(columns[4]!).click({ position: { x: 20, y: 624 } });
        await vi.waitFor(() => expect(ghostIn(columns[4]!)).not.toBeNull());
        expect(ghostIn(col)).toBeNull();
        expectSameRect(before, rect(col));
        await userEvent.keyboard("{Escape}");
        expect(ghosts(host).length).toBe(0);
        screen.unmount();
        host.remove();
      }
    }
  });

  it("appears for New event opened by keyboard and is never focused", async () => {
    const { host, screen } = await mount();
    const trigger = screen.getByRole("button", { name: m.calendar_new_event() });
    await expect.element(trigger).toBeEnabled();
    (trigger.element() as HTMLElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.element(editorForm(screen)).toBeVisible();
    await vi.waitFor(() => expect(ghosts(host).length).toBe(1));

    const panelEl = host.querySelector<HTMLElement>("aside.panel")!;
    for (const key of ["{Tab}", "{Tab}", "{Shift>}{Tab}{/Shift}"]) {
      await userEvent.keyboard(key);
      expect(panelEl.contains(document.activeElement)).toBe(true);
      expect((document.activeElement as HTMLElement).closest(".placeholder")).toBeNull();
    }
    await userEvent.keyboard("{Escape}");
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    expect(ghosts(host).length).toBe(0);
    await vi.waitFor(() => expect(document.activeElement).toBe(trigger.element()));
    screen.unmount();
  });
});

describe("CalendarPage placeholder follows the panel fields", () => {
  const field = (screen: Awaited<ReturnType<typeof mount>>["screen"], label: string) =>
    screen.getByLabelText(label);
  const allDaySwitch = (screen: Awaited<ReturnType<typeof mount>>["screen"]) =>
    screen.getByRole("switch", { name: m.calendar_all_day() });

  it("moves and resizes with the times and dates, and shows the typed title", async () => {
    const { host, screen, columns } = await mount();
    const [, col1, col2] = columns as [HTMLElement, HTMLElement, HTMLElement];
    const scroller = host.querySelector<HTMLElement>(".scroll")!;
    const offset = (el: Element, column: Element) => rect(el).y - rect(column).y;

    await page.elementLocator(col1).click({ position: { x: 20, y: 480 } });
    await expect.element(editorForm(screen)).toBeVisible();
    await vi.waitFor(() => expect(ghostIn(col1)).not.toBeNull());
    const columnBefore = rect(col1);
    const scrollBefore = scroller.scrollTop;

    await field(screen, m.calendar_field_title()).fill("Sprint review");
    await vi.waitFor(() => expect(ghostIn(col1)?.textContent?.trim()).toBe("Sprint review"));

    // 09:00 to 11:00: 432 px down, 96 px tall.
    await field(screen, m.calendar_field_start_time()).fill("09:00");
    await vi.waitFor(() => expect(offset(ghostIn(col1)!, col1)).toBeCloseTo(432, 0));
    expect(rect(ghostIn(col1)!).height).toBeCloseTo(96, 0);

    await field(screen, m.calendar_field_end_time()).fill("12:30");
    await vi.waitFor(() => expect(rect(ghostIn(col1)!).height).toBeCloseTo(168, 0));

    // Ending the next day: cut at midnight, the rest drawn on the next day.
    await field(screen, m.calendar_field_end_date()).fill(col2.dataset.day!);
    await vi.waitFor(() => expect(ghostIn(col2)).not.toBeNull());
    expect(offset(ghostIn(col1)!, col1)).toBeCloseTo(432, 0);
    expect(rect(ghostIn(col1)!).height).toBeCloseTo(24 * 48 - 432, 0);
    expect(offset(ghostIn(col2)!, col2)).toBeCloseTo(0, 0);
    expect(rect(ghostIn(col2)!).height).toBeCloseTo(600, 0);

    // An end before the start draws nothing; Save shows the editor's error.
    await field(screen, m.calendar_field_end_date()).fill(col1.dataset.day!);
    await field(screen, m.calendar_field_end_time()).fill("08:00");
    await vi.waitFor(() => expect(ghosts(host).length).toBe(0));
    await screen.getByRole("button", { name: m.calendar_save() }).click();
    await expect.element(screen.getByText(m.calendar_error_range())).toBeVisible();

    await field(screen, m.calendar_field_end_time()).fill("10:00");
    await vi.waitFor(() => expect(ghosts(host).length).toBe(1));

    // All day moves it out of the hours into a chip at the top of its day.
    await allDaySwitch(screen).click();
    await vi.waitFor(() => expect(col1.querySelector(".placeholder.all-day")).not.toBeNull());
    expect(host.querySelector(".event.placeholder")).toBeNull();
    expect(host.querySelector(".banners")).toBeNull();
    const chip = col1.querySelector<HTMLElement>(".placeholder.all-day")!;
    expect(rect(chip).y).toBeGreaterThanOrEqual(rect(scroller).y);
    expect(rect(chip).y).toBeLessThan(rect(scroller).y + 30);
    expect(chip.textContent?.trim()).toBe("Sprint review");

    await allDaySwitch(screen).click();
    await vi.waitFor(() => expect(host.querySelector(".event.placeholder")).not.toBeNull());
    expect(host.querySelector(".placeholder.all-day")).toBeNull();

    // None of it moved the grid.
    expectSameRect(columnBefore, rect(col1));
    expect(scroller.scrollTop).toBe(scrollBefore);

    screen.unmount();
  });

  it("follows keyboard-only editing", async () => {
    const { host, screen } = await mount();
    const trigger = screen.getByRole("button", { name: m.calendar_new_event() });
    await expect.element(trigger).toBeEnabled();
    (trigger.element() as HTMLElement).focus();
    await userEvent.keyboard("{Enter}");
    await expect.element(editorForm(screen)).toBeVisible();
    const title = field(screen, m.calendar_field_title());
    await vi.waitFor(() => expect(document.activeElement).toBe(title.element()));

    await userEvent.keyboard("Kickoff");
    await vi.waitFor(() =>
      expect(host.querySelector(".placeholder")?.textContent?.trim()).toBe("Kickoff"),
    );

    // Tab to All day and switch it with Space, then back.
    await userEvent.keyboard("{Tab}");
    expect(document.activeElement).toBe(allDaySwitch(screen).element());
    expect((document.activeElement as HTMLElement).matches(":focus-visible")).toBe(true);
    await userEvent.keyboard(" ");
    await vi.waitFor(() => expect(host.querySelector(".placeholder.all-day")).not.toBeNull());
    await userEvent.keyboard(" ");
    await vi.waitFor(() => expect(host.querySelector(".event.placeholder")).not.toBeNull());
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(title.element());

    await userEvent.keyboard("{Escape}");
    await expect.element(editorForm(screen)).not.toBeInTheDocument();
    expect(ghosts(host).length).toBe(0);
    await vi.waitFor(() => expect(document.activeElement).toBe(trigger.element()));
    screen.unmount();
  });

  it("cuts a long title inside the block in de and ru, dark and light", async () => {
    const long = {
      de: "Quartalsplanungsbesprechung mit dem gesamten Entwicklungsteam",
      ru: "Ежеквартальное совещание по планированию со всей командой разработки",
    } as const;
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const { host, screen, columns } = await mount();
        const col = columns[3]!;
        await page.elementLocator(col).click({ position: { x: 20, y: 480 } });
        await expect.element(editorForm(screen)).toBeVisible();
        await vi.waitFor(() => expect(ghostIn(col)).not.toBeNull());
        const before = rect(col);
        const blockBefore = rect(ghostIn(col)!);

        await field(screen, m.calendar_field_title()).fill(long[lang]);
        await vi.waitFor(() => expect(ghostIn(col)?.textContent?.trim()).toBe(long[lang]));
        const block = ghostIn(col)!;
        const label = block.querySelector<HTMLElement>(".title")!;
        expectTextFits(label);
        expect(rect(label).x + rect(label).width).toBeLessThanOrEqual(
          rect(block).x + rect(block).width + 0.5,
        );
        // The title does not grow the block or the column.
        expectSameRect(blockBefore, rect(block));
        expectSameRect(before, rect(col));

        await allDaySwitch(screen).click();
        await vi.waitFor(() => expect(col.querySelector(".placeholder.all-day")).not.toBeNull());
        const chip = col.querySelector<HTMLElement>(".placeholder.all-day")!;
        expectTextFits(chip.querySelector<HTMLElement>(".title")!);
        expect(rect(chip).x + rect(chip).width).toBeLessThanOrEqual(before.x + before.width + 0.5);
        expectSameRect(before, rect(col));

        await userEvent.keyboard("{Escape}");
        expect(ghosts(host).length).toBe(0);
        screen.unmount();
        host.remove();
      }
    }
  });
});
