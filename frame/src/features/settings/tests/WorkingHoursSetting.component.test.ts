import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import CalendarTimePage from "../components/sections/CalendarTimePage.svelte";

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

async function mount(width = 640) {
  await page.viewport(1200, 900);
  const host = document.createElement("div");
  host.style.width = `${width}px`;
  document.body.append(host);
  const screen = await render(CalendarTimePage, { target: host });
  const days = () => host.querySelector<HTMLElement>(".days")!;
  const chips = () => [...days().querySelectorAll<HTMLButtonElement>("button")];
  const trigger = (label: string) =>
    host.querySelector<HTMLButtonElement>(`button.ui-select[aria-label="${label}"]`)!;
  await vi.waitFor(() => expect(days()).not.toBeNull());
  // The accounts block above is lazy; wait for it so the rows are measured once settled.
  await vi.waitFor(() => expect(host.textContent).not.toContain(m.surface_loading()));
  return { host, screen, days, chips, trigger };
}

/** The settings row that holds `control`. */
const rowOf = (control: Element) => control.closest<HTMLElement>("[data-setting]")!;

beforeEach(() => {
  native.prefs.reset();
  // The fixture reports every feature as off; Settings search only lists Calendar when it is on.
  native.prefs.enabled = () => true;
  native.prefs.values["calendar.work_days"] = "1,2,3,4,5";
  native.prefs.values["calendar.work_start"] = "09:00";
  native.prefs.values["calendar.work_end"] = "17:00";
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("Calendar settings: working hours", () => {
  it("writes the sorted list of working days when a day is toggled", async () => {
    const { screen, chips } = await mount();
    // Chips run Monday to Sunday; index 5 is Saturday and index 0 is Monday.
    expect(chips().map((chip) => chip.getAttribute("aria-pressed"))).toEqual([
      "true",
      "true",
      "true",
      "true",
      "true",
      "false",
      "false",
    ]);

    await userEvent.click(chips()[5]!);
    await vi.waitFor(() => expect(native.prefs.values["calendar.work_days"]).toBe("1,2,3,4,5,6"));

    await userEvent.click(chips()[0]!);
    await vi.waitFor(() => expect(native.prefs.values["calendar.work_days"]).toBe("2,3,4,5,6"));
    screen.unmount();
  });

  it("keeps the last working day on", async () => {
    native.prefs.values["calendar.work_days"] = "3";
    const { screen, chips } = await mount();
    expect(chips()[2]!.disabled).toBe(true);
    // A disabled button ignores the click, so the stored list stays as it is.
    chips()[2]!.click();
    expect(native.prefs.values["calendar.work_days"]).toBe("3");
    screen.unmount();
  });

  it("does not offer an end time before or at the start", async () => {
    const { screen, trigger } = await mount();
    const end = trigger(fieldLabel("calendar.work_end"));
    expect(rowOf(end).dataset.setting).toBe("calendar.work_end");
    await userEvent.click(end);
    // Half-hour steps from 09:30 to 23:30 are 29 choices.
    expect(page.getByRole("option").elements().length).toBe(29);
    await userEvent.keyboard("{Escape}");

    native.prefs.values["calendar.work_start"] = "12:00";
    await userEvent.click(end);
    // Only the times after 12:00 remain: 12:30 to 23:30, 23 choices.
    expect(page.getByRole("option").elements().length).toBe(23);
    await userEvent.keyboard("{Escape}");
    screen.unmount();
  });

  it("is found by Settings search", async () => {
    const { searchSettings } = await import("../lib/settings-model");
    for (const [label, id] of [
      [m.calendar_work_days(), "calendar.work_days"],
      [m.calendar_work_start(), "calendar.work_start"],
      [m.calendar_work_end(), "calendar.work_end"],
    ] as const) {
      expect(
        searchSettings(label).some((hit) => hit.id === id && hit.section === "calendar-time"),
        label,
      ).toBe(true);
    }
  });

  it("does not move the neighbouring rows when a day changes", async () => {
    const { screen, days, chips, trigger } = await mount();
    const group = rowOf(days()).parentElement!;
    const startRow = rowOf(trigger(fieldLabel("calendar.work_start")));
    const endRow = rowOf(trigger(fieldLabel("calendar.work_end")));
    const before = {
      group: rect(group),
      days: rect(days()),
      start: rect(startRow),
      end: rect(endRow),
    };
    const chipsBefore = chips().map(rect);

    await userEvent.click(chips()[5]!);
    await vi.waitFor(() => expect(native.prefs.values["calendar.work_days"]).toBe("1,2,3,4,5,6"));

    expectSameRect(before.start, rect(startRow));
    expectSameRect(before.end, rect(endRow));
    expectSameRect(before.days, rect(days()));
    expectSameRect(before.group, rect(group));
    chips()
      .map(rect)
      .forEach((after, i) => expectSameRect(chipsBefore[i]!, after));
    screen.unmount();
  });

  it("fits long German and Russian labels, dark and light, at a narrow width", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        native.prefs.values["calendar.work_start"] = "08:00";
        native.prefs.values["calendar.work_end"] = "18:30";
        const { host, screen, days, trigger } = await mount(420);
        const hostBox = rect(host);
        const row = rowOf(days());
        const box = rect(row);
        expect(box.x + box.width).toBeLessThanOrEqual(hostBox.x + hostBox.width + 0.5);
        expect(rect(days()).x + rect(days()).width).toBeLessThanOrEqual(box.x + box.width + 0.5);
        for (const label of [fieldLabel("calendar.work_start"), fieldLabel("calendar.work_end")]) {
          const select = trigger(label);
          const value = select.querySelector<HTMLElement>(".value")!;
          expect(
            value.scrollWidth <= value.clientWidth + 1 ||
              getComputedStyle(value).textOverflow === "ellipsis",
            label,
          ).toBe(true);
        }
        screen.unmount();
        host.remove();
      }
    }
  });

  it("works with the keyboard and keeps focus inside the section", async () => {
    const { screen, host, chips, trigger } = await mount();
    const first = chips()[0]!;
    first.focus();
    await userEvent.keyboard("{Space}");
    await vi.waitFor(() => expect(native.prefs.values["calendar.work_days"]).toBe("2,3,4,5"));
    await expect.poll(() => document.activeElement).toBe(first);
    expect(first.matches(":focus-visible")).toBe(true);

    await userEvent.keyboard("{Tab}");
    expect(document.activeElement).toBe(chips()[1]);
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(first);

    const end = trigger(fieldLabel("calendar.work_end"));
    end.focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}{Escape}");
    await expect.poll(() => document.activeElement).toBe(end);
    expect(host.contains(document.activeElement)).toBe(true);
    expect(native.prefs.values["calendar.work_end"]).toBe("17:00");
    screen.unmount();
  });
});

/** The label of a Calendar working hours field in the interface language. */
function fieldLabel(id: "calendar.work_days" | "calendar.work_start" | "calendar.work_end") {
  if (id === "calendar.work_days") return m.calendar_work_days();
  if (id === "calendar.work_start") return m.calendar_work_start();
  return m.calendar_work_end();
}
