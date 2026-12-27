// Views, navigation, search and keys. Events and accounts have files of their own.
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { calendar, dayKey, eventOpen, linkOf, newEvent } from "$domain/calendar";
import CalendarPage from "../components/CalendarPage.svelte";
import { native, ok } from "./calendar-native";
import {
  at,
  eventButton,
  occurrence,
  resetCalendar,
  setup,
  startServer,
  today,
} from "./calendar-page";

// These tests drive the full editor; quick add (T-719) has its own test.
vi.mock("$domain/preferences", async (importOriginal) => {
  const real = await importOriginal<typeof import("$domain/preferences")>();
  const value: typeof real.preferences.value = (key) =>
    key === "calendar.quick_create" ? "false" : real.preferences.value(key);
  return { ...real, preferences: { ...real.preferences, value } };
});
vi.mock("$shared/ipc/bindings", async () => (await import("./calendar-native")).nativeBindings());
vi.mock("$domain/resources", async () => (await import("./calendar-native")).resources);
vi.mock("$domain/tabs", async () => (await import("./calendar-native")).profileTabs);

beforeEach(startServer);
afterEach(resetCalendar);

test("switches between day, week, month and agenda, by button and by key", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();

  await screen.getByRole("radio", { name: "Month" }).click();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  expect(screen.container.querySelector(".weeks")).not.toBeNull();

  await screen.getByRole("radio", { name: "Agenda" }).click();
  await expect.element(screen.getByRole("heading", { level: 3 }).first()).toBeVisible();
  expect(screen.container.querySelector(".agenda")).not.toBeNull();

  await page.getByRole("radio", { name: "Day", exact: true }).click();
  expect(screen.container.querySelectorAll(".column")).toHaveLength(1);

  // Keys act on the page, not inside a form.
  document.body.focus();
  await userEvent.keyboard("w");
  await vi.waitFor(() => expect(screen.container.querySelectorAll(".column")).toHaveLength(7));
  await userEvent.keyboard("m");
  await vi.waitFor(() => expect(screen.container.querySelector(".weeks")).not.toBeNull());
  await userEvent.keyboard("t");
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
});

test("two resources with the same UID and start are both listed in day, week and agenda", async () => {
  native.server.events.push(
    occurrence({ uid: "twin", summary: "Twin one", start: at("16:00:00"), end: at("17:00:00") }),
    occurrence({ uid: "twin", summary: "Twin two", start: at("16:00:00"), end: at("17:00:00") }),
  );
  const screen = await setup();
  for (const view of ["Day", "Week", "Agenda"]) {
    await screen.getByRole("radio", { name: view, exact: true }).click();
    await expect.element(eventButton(screen, /Twin one/u)).toBeVisible();
    await expect.element(eventButton(screen, /Twin two/u)).toBeVisible();
  }
});

test("two all-day resources with the same UID are both listed in the month", async () => {
  const tomorrow = dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1));
  const after = dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() + 2));
  native.server.events.push(
    occurrence({ uid: "twin", summary: "Twin one", all_day: true, start: tomorrow, end: after }),
    occurrence({ uid: "twin", summary: "Twin two", all_day: true, start: tomorrow, end: after }),
  );
  const screen = await setup();
  await screen.getByRole("radio", { name: "Month" }).click();
  await expect.element(eventButton(screen, /Twin one/u)).toBeVisible();
  await expect.element(eventButton(screen, /Twin two/u)).toBeVisible();
});

test("the Today button and arrows move the view", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  await screen.getByRole("button", { name: "Next" }).last().click();
  await expect.element(eventButton(screen, /Standup/u)).not.toBeInTheDocument();
  await screen.getByRole("button", { name: "Today" }).click();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
});

test("opens on the event another surface asked for, on its own day", async () => {
  const later = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 21);
  const start = `${dayKey(later)}T15:00:00`;
  native.server.events = [
    occurrence({
      uid: "far",
      summary: "Offsite dinner",
      start,
      end: `${dayKey(later)}T17:00:00`,
    }),
  ];
  eventOpen.open(linkOf(native.server.events[0]!));
  const screen = await setup();
  await expect.element(screen.getByRole("heading", { name: "Offsite dinner" })).toBeVisible();
  expect(eventOpen.pending()).toBeNull();
});

test("opens on the event a clicked reminder named", async () => {
  const later = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 21);
  const start = `${dayKey(later)}T15:00:00`;
  native.server.events = [
    occurrence({
      uid: "far",
      summary: "Offsite dinner",
      start,
      end: `${dayKey(later)}T17:00:00`,
    }),
  ];
  native.takeOpen.mockResolvedValueOnce(ok({ calendar_id: "work", uid: "far", at: start }));
  const screen = await setup();
  await expect.element(screen.getByRole("heading", { name: "Offsite dinner" })).toBeVisible();
  expect(eventOpen.pending()).toBeNull();
});

test("today highlight in MiniMonth, MonthGrid and AgendaList updates after midnight", async () => {
  const before = new Date(today.getFullYear(), today.getMonth(), today.getDate(), 23, 59, 30);
  const tomorrow = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1, 0, 0, 30);
  vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
  vi.setSystemTime(before);
  try {
    native.server.events = [
      occurrence({
        uid: "today-ev",
        summary: "Today event",
        start: at("10:00:00"),
        end: at("11:00:00"),
      }),
      occurrence({
        uid: "tomorrow-ev",
        summary: "Tomorrow event",
        start: `${dayKey(tomorrow)}T10:00:00`,
        end: `${dayKey(tomorrow)}T11:00:00`,
      }),
    ];
    const screen = await setup();
    await expect.element(screen.getByText("Today event")).toBeVisible();

    const miniCurrent = () =>
      screen.container.querySelector('.mini .day[aria-current="date"]')?.textContent?.trim();
    expect(miniCurrent()).toBe(String(today.getDate()));

    await screen.getByRole("radio", { name: "Month" }).click();
    const monthToday = () =>
      screen.container.querySelector(".month .cell[data-today] .number")?.textContent?.trim();
    expect(monthToday()).toBe(String(today.getDate()));

    vi.setSystemTime(tomorrow);
    await vi.advanceTimersByTimeAsync(60_000);
    await expect.poll(miniCurrent).toBe(String(tomorrow.getDate()));
    await expect.poll(monthToday).toBe(String(tomorrow.getDate()));

    await screen.getByRole("radio", { name: "Agenda" }).click();
    await expect
      .poll(() => screen.container.querySelector(".agenda .day[data-today]")?.textContent)
      .toContain("Tomorrow event");
  } finally {
    vi.useRealTimers();
  }
});

test("arrow keys inside the calendar sidebar do not step the main view", async () => {
  const screen = await setup();
  const heading = screen.container.querySelector(".toolbar h1")!;
  const before = heading.textContent;

  const miniDay = screen.container.querySelector<HTMLButtonElement>(".mini .day")!;
  miniDay.focus();
  await userEvent.keyboard("{ArrowLeft}{ArrowRight}{ArrowUp}{ArrowDown}");
  expect(heading.textContent).toBe(before);

  const calendarCheck = screen.container.querySelector<HTMLInputElement>(
    ".sidebar input[type='checkbox']",
  )!;
  calendarCheck.focus();
  await userEvent.keyboard("{ArrowLeft}{ArrowRight}");
  expect(heading.textContent).toBe(before);
});

test("opening a side panel moves focus into .panel and restores it on close", async () => {
  const screen = await setup();

  const newBtn = screen.getByRole("button", { name: "New event" });
  await newBtn.click();
  await vi.waitFor(() => {
    const panel = screen.container.querySelector(".panel");
    expect(panel && panel.contains(document.activeElement)).toBe(true);
  });
  await userEvent.keyboard("{Escape}");
  await expect.element(newBtn).toHaveFocus();

  const recurringBtn = eventButton(screen, /Weekly sync/u);
  await recurringBtn.click();
  await vi.waitFor(() => {
    const panel = screen.container.querySelector(".panel");
    expect(panel && panel.contains(document.activeElement)).toBe(true);
  });
  await screen.getByRole("button", { name: "Edit" }).click();
  await vi.waitFor(() => {
    const panel = screen.container.querySelector(".panel .scope");
    expect(panel && panel.contains(document.activeElement)).toBe(true);
  });
  await userEvent.keyboard("{Escape}");
  await expect.element(recurringBtn).toHaveFocus();
});

test("Escape while an input method composes keeps the side panel open; a plain Escape closes it", async () => {
  const screen = await setup();
  await screen.getByRole("button", { name: "New event" }).click();
  await vi.waitFor(() => expect(screen.container.querySelector(".panel")).not.toBeNull());
  const send = (init: KeyboardEventInit) =>
    document.activeElement!.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true, ...init }),
    );
  send({ isComposing: true });
  send({ keyCode: 229 });
  expect(screen.container.querySelector(".panel")).not.toBeNull();
  send({});
  await vi.waitFor(() => expect(screen.container.querySelector(".panel")).toBeNull());
});

test("remounting CalendarPage restores view, anchor and events without a Loading state", async () => {
  const first = await setup();
  await first.getByRole("radio", { name: "Month" }).click();
  await first.getByRole("button", { name: "Next" }).last().click();
  const headingBefore = first.container.querySelector(".toolbar h1")!.textContent;
  expect(calendar.view()).toBe("month");

  await first.unmount();

  const second = await render(CalendarPage);
  await expect
    .element(second.container.querySelector<HTMLElement>(".toolbar h1")!)
    .toHaveTextContent(headingBefore!);
  expect(calendar.view()).toBe("month");
  expect(second.container.textContent).not.toContain("Loading");
});

test("a new event asked for by Mail opens the editor with its title and notes (T-713)", async () => {
  newEvent.open({ summary: "Budget review", description: "From Ann\n\nFriday?" });
  const screen = await setup();
  await expect.element(screen.getByLabelText("Title")).toHaveValue("Budget review");
  await expect.element(screen.getByLabelText("Notes")).toHaveValue("From Ann\n\nFriday?");
  expect(newEvent.pending()).toBeNull();
  // Nothing is saved until the person saves it.
  expect(native.create).not.toHaveBeenCalled();
});

test("search lists matching events and opens the chosen one on its day (T-717)", async () => {
  const later = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 40);
  const budget = occurrence({
    uid: "budget",
    summary: "Budget review",
    location: "Room 4",
    start: `${dayKey(later)}T15:00:00`,
    end: `${dayKey(later)}T16:00:00`,
  });
  native.server.events = [...native.server.events, budget];
  native.search.mockResolvedValue(ok({ occurrences: [budget], truncated: false }));
  const screen = await setup();
  const before = screen.container.querySelector<HTMLElement>(".toolbar")!.getBoundingClientRect();
  await screen.getByRole("searchbox", { name: "Search events" }).fill("budget");
  await vi.waitFor(() => expect(native.search).toHaveBeenLastCalledWith("budget"));
  const results = screen.getByRole("listbox", { name: "Matching events" });
  await expect.element(results.getByRole("option", { name: /Budget review/u })).toBeVisible();
  // The results hang over the page: the toolbar keeps its size.
  expect(screen.container.querySelector<HTMLElement>(".toolbar")!.getBoundingClientRect()).toEqual(
    before,
  );
  await results.getByRole("option", { name: /Budget review/u }).click();
  await expect.element(screen.getByRole("heading", { name: "Budget review" })).toBeVisible();
  await expect.element(results).not.toBeInTheDocument();
});

test("search says when nothing matches", async () => {
  native.search.mockResolvedValue(ok({ occurrences: [], truncated: false }));
  const screen = await setup();
  await screen.getByRole("searchbox", { name: "Search events" }).fill("nothing here");
  await expect.element(screen.getByText("No events match.")).toBeVisible();
});

test("the year view shows twelve months, marks busy days and opens a day (T-720)", async () => {
  const screen = await setup();
  await screen.getByRole("radio", { name: "Year" }).click();
  const year = screen.getByRole("region", { name: "Year" });
  await expect.element(year).toBeVisible();
  expect(year.element().querySelectorAll("section.month")).toHaveLength(12);
  const busyToday = year.getByRole("button", { name: /has events$/u }).first();
  await expect.element(busyToday).toHaveAttribute("aria-current", "date");
  await busyToday.click();
  await expect.element(screen.getByRole("radio", { name: "Day", exact: true })).toBeChecked();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
});

test("x shows the multi-day view of the set span and y the year (T-720)", async () => {
  const screen = await setup();
  document.body.focus();
  await userEvent.keyboard("x");
  await expect.element(screen.getByRole("radio", { name: "4 days" })).toBeChecked();
  await vi.waitFor(() => expect(screen.container.querySelectorAll(".column")).toHaveLength(4));
  await userEvent.keyboard("y");
  await expect.element(screen.getByRole("region", { name: "Year" })).toBeVisible();
});

test("go to date moves the view to the chosen day (T-720)", async () => {
  const screen = await setup();
  await screen.getByRole("radio", { name: "Day", exact: true }).click();
  document.body.focus();
  await userEvent.keyboard("g");
  const dialog = screen.getByRole("dialog", { name: "Go to date" });
  await expect.element(dialog).toBeVisible();
  // The own date field (T-738) reads a year-first date in every format.
  await dialog.getByLabelText("Date", { exact: true }).fill("2031-03-14");
  await dialog.getByRole("button", { name: "Go" }).click();
  await expect.element(dialog).not.toBeInTheDocument();
  // The title's full form is its name; a narrow toolbar may show a shorter one (T-761).
  await expect
    .element(screen.getByRole("heading", { level: 1 }))
    .toHaveAccessibleName(/14.*2031|2031.*14/u);
});

test("n and p step the view, c starts a new event, ? lists the keys (T-730)", async () => {
  const screen = await setup();
  const heading = () => screen.container.querySelector(".toolbar h1")!.textContent;
  const start = heading();
  document.body.focus();
  await userEvent.keyboard("n");
  await vi.waitFor(() => expect(heading()).not.toBe(start));
  await userEvent.keyboard("p");
  await vi.waitFor(() => expect(heading()).toBe(start));
  await userEvent.keyboard("k");
  await vi.waitFor(() => expect(heading()).not.toBe(start));
  await userEvent.keyboard("j");
  await vi.waitFor(() => expect(heading()).toBe(start));

  await userEvent.keyboard("c");
  await expect.element(screen.getByRole("heading", { name: "New event" })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect.element(screen.getByRole("heading", { name: "New event" })).not.toBeInTheDocument();

  document.body.focus();
  await userEvent.keyboard("?");
  const keys = screen.getByRole("region", { name: "Keyboard shortcuts" });
  await expect.element(keys).toBeVisible();
  await expect.element(keys.getByText("Go to today")).toBeVisible();
  await userEvent.keyboard("?");
  await expect.element(keys).not.toBeInTheDocument();
});

test("typing in a field never triggers a shortcut (T-730)", async () => {
  native.search.mockResolvedValue(ok({ occurrences: [], truncated: false }));
  const screen = await setup();
  const heading = screen.container.querySelector(".toolbar h1")!.textContent;
  await screen.getByRole("searchbox", { name: "Search events" }).fill("");
  await userEvent.keyboard("ncp?");
  await expect
    .element(screen.getByRole("searchbox", { name: "Search events" }))
    .toHaveValue("ncp?");
  expect(screen.container.querySelector(".toolbar h1")!.textContent).toBe(heading);
  await expect.element(screen.getByRole("heading", { name: "New event" })).not.toBeInTheDocument();
});

test("Backspace on an open event asks before deleting it (T-730)", async () => {
  const screen = await setup();
  await eventButton(screen, /Standup/u).click();
  await expect.element(screen.getByRole("heading", { name: "Standup" })).toBeVisible();
  document.body.focus();
  await userEvent.keyboard("{Backspace}");
  await expect.element(screen.getByText("Delete this event?")).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
  await screen.getByRole("button", { name: "Delete" }).click();
  await vi.waitFor(() => expect(native.remove).toHaveBeenCalledWith("work", "standup"));
});

test("Backspace on a repeating event asks which events (T-730)", async () => {
  const screen = await setup();
  await eventButton(screen, /Weekly sync/u).click();
  document.body.focus();
  await userEvent.keyboard("{Delete}");
  await expect.element(screen.getByRole("button", { name: "All events" })).toBeVisible();
  expect(native.remove).not.toHaveBeenCalled();
});

test("the Calendar toolbar has no Print button; printing is not offered here (DEC-073)", async () => {
  const screen = await setup();
  await expect.element(eventButton(screen, /Standup/u)).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "New event" }).first()).toBeVisible();
  const names = [...screen.container.querySelectorAll<HTMLElement>(".toolbar button")].map(
    (button) => button.getAttribute("aria-label") ?? button.textContent?.trim(),
  );
  expect(names).toContain("New event");
  expect(names).not.toContain("Print");
});

// T-761: the week title read '7 – 13 Dec 2…' beside the open editor. It now shows a whole
// form that fits, and switching views changes the words without moving a control (DEC-022).
test("the week title stays whole beside the editor and a view switch moves no control", async () => {
  await page.viewport(1280, 800);
  calendar.setView("week");
  calendar.setAnchor(new Date(2026, 11, 9));
  const screen = await render(CalendarPage);
  screen.container.style.cssText = "inline-size:1200px;block-size:760px";
  await screen.getByRole("button", { name: "New event" }).first().click();
  await expect.element(screen.getByRole("form", { name: "New event" })).toBeVisible();
  const toolbar = screen.container.querySelector<HTMLElement>(".toolbar")!;
  const heading = () => toolbar.querySelector<HTMLElement>("h1")!;
  const loading = toolbar.querySelector<HTMLElement>(".status")!;
  await expect.poll(() => loading.textContent).toBe("");
  await expect.poll(() => heading().textContent).toMatch(/7.*13/u);
  // Whole, not cut with an ellipsis; the full range stays its name.
  expect(heading().scrollWidth).toBeLessThanOrEqual(heading().clientWidth);
  expect(heading().getAttribute("aria-label")).toMatch(/7.*13.*2026/u);

  const controls = () =>
    [...toolbar.children]
      .filter((child) => !child.classList.contains("calendar-title"))
      .map((child) => {
        const box = child.getBoundingClientRect();
        return [Math.round(box.left), Math.round(box.top)];
      });
  const before = controls();
  await screen.getByRole("radio", { name: "Month" }).click();
  await expect.poll(() => heading().getAttribute("aria-label")).toMatch(/December 2026/u);
  await expect.poll(() => loading.textContent).toBe("");
  expect(heading().scrollWidth).toBeLessThanOrEqual(heading().clientWidth);
  expect(controls()).toEqual(before);
  await screen.getByRole("radio", { name: "Week" }).click();
  await expect.poll(() => heading().getAttribute("aria-label")).toMatch(/7.*13/u);
  await expect.poll(() => loading.textContent).toBe("");
  expect(controls()).toEqual(before);
});
