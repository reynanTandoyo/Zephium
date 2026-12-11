import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import GeneralPage from "../components/sections/GeneralPage.svelte";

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
  const screen = await render(GeneralPage, { target: host });
  const trigger = (label: string) =>
    host.querySelector<HTMLButtonElement>(`button.ui-select[aria-label="${label}"]`)!;
  await vi.waitFor(() => expect(trigger(m.pref_time_format())).not.toBeNull());
  return { host, screen, trigger };
}

/** The settings row that holds `control`. */
const rowOf = (control: Element) => control.closest<HTMLElement>("[data-setting]")!;

beforeEach(() => {
  native.prefs.reset();
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("General settings: date format (T-738)", () => {
  it("sits between the time format and the week start and writes the one chosen", async () => {
    const { screen, trigger } = await mount();
    const time = trigger(m.pref_time_format());
    const date = trigger(m.pref_date_format());
    const week = trigger(m.pref_week_start());
    expect(rowOf(date).dataset.setting).toBe("general.date-format");
    expect(rect(rowOf(time)).y).toBeLessThan(rect(rowOf(date)).y);
    expect(rect(rowOf(date)).y).toBeLessThan(rect(rowOf(week)).y);
    await expect.element(screen.getByText(m.pref_date_format_help())).toBeVisible();

    await userEvent.click(date);
    expect(
      page
        .getByRole("option")
        .elements()
        .map((option) => option.textContent?.trim()),
    ).toEqual([m.pref_date_format_option_system(), "DD.MM.YYYY", "MM/DD/YYYY", "YYYY-MM-DD"]);
    await page.getByRole("option", { name: "YYYY-MM-DD" }).click();
    await vi.waitFor(() => expect(native.prefs.values["ui.date-format"]).toBe("ymd"));
    screen.unmount();
  });
});

describe("General settings: time format and first day of the week", () => {
  it("shows both choices with their options and writes the one chosen", async () => {
    native.prefs.values["ui.time-format"] = "system";
    native.prefs.values["ui.week-start"] = "system";
    const { screen, trigger } = await mount();
    const format = trigger(m.pref_time_format());
    const week = trigger(m.pref_week_start());
    expect(rowOf(format).dataset.setting).toBe("general.time-format");
    expect(rowOf(week).dataset.setting).toBe("general.week-start");
    expect(format.textContent).toContain(m.pref_time_format_option_system());
    await expect.element(screen.getByText(m.pref_time_format_help())).toBeVisible();
    await expect.element(screen.getByText(m.pref_week_start_help())).toBeVisible();

    await userEvent.click(format);
    expect(
      page
        .getByRole("option")
        .elements()
        .map((option) => option.textContent?.trim()),
    ).toEqual([
      m.pref_time_format_option_system(),
      m.pref_time_format_option_12h(),
      m.pref_time_format_option_24h(),
    ]);
    await page.getByRole("option", { name: m.pref_time_format_option_24h() }).click();
    await vi.waitFor(() => expect(native.prefs.values["ui.time-format"]).toBe("24h"));
    await vi.waitFor(() => expect(format.textContent).toContain(m.pref_time_format_option_24h()));

    await userEvent.click(week);
    // The time format's list may still be closing: wait for the week's alone.
    await vi.waitFor(() =>
      expect(
        page
          .getByRole("option")
          .elements()
          .map((option) => option.textContent?.trim()),
      ).toEqual([
        m.pref_week_start_option_system(),
        m.pref_week_start_option_sunday(),
        m.pref_week_start_option_monday(),
        m.pref_week_start_option_saturday(),
      ]),
    );
    await page.getByRole("option", { name: m.pref_week_start_option_saturday() }).click();
    await vi.waitFor(() => expect(native.prefs.values["ui.week-start"]).toBe("saturday"));
    screen.unmount();
  });

  it("is chosen with the keyboard and keeps the rows in place", async () => {
    native.prefs.values["ui.time-format"] = "system";
    native.prefs.values["ui.week-start"] = "system";
    const { screen, trigger } = await mount();
    const format = trigger(m.pref_time_format());
    const week = trigger(m.pref_week_start());
    const rows = [rowOf(format), rowOf(week)];
    const before = rows.map(rect);

    week.focus();
    await userEvent.keyboard("{Enter}");
    rows.map(rect).forEach((after, i) => expectSameRect(before[i]!, after));
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await vi.waitFor(() => expect(native.prefs.values["ui.week-start"]).toBe("monday"));
    await expect.poll(() => document.activeElement).toBe(week);
    expect(week.matches(":focus-visible")).toBe(true);

    // Escape closes the list without a change and gives focus back.
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}{Escape}");
    await expect.poll(() => document.activeElement).toBe(week);
    expect(native.prefs.values["ui.week-start"]).toBe("monday");

    // Shift+Tab reaches the date format above it (T-738), then the time format.
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(trigger(m.pref_date_format()));
    await userEvent.keyboard("{Shift>}{Tab}{/Shift}");
    expect(document.activeElement).toBe(format);
    await userEvent.keyboard("{Enter}{ArrowDown}{Enter}");
    await vi.waitFor(() => expect(native.prefs.values["ui.time-format"]).toBe("12h"));
    rows.map(rect).forEach((after, i) => expectSameRect(before[i]!, after));
    screen.unmount();
  });

  it("fits long labels in de and ru, dark and light, at a narrow width", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        native.prefs.values["ui.time-format"] = "24h";
        native.prefs.values["ui.week-start"] = "saturday";
        const { host, screen, trigger } = await mount(420);
        const hostBox = rect(host);
        for (const label of [m.pref_time_format(), m.pref_week_start()]) {
          const select = trigger(label);
          const row = rowOf(select);
          const box = rect(row);
          expect(box.x + box.width).toBeLessThanOrEqual(hostBox.x + hostBox.width + 0.5);
          expect(rect(select).x + rect(select).width).toBeLessThanOrEqual(box.x + box.width + 0.5);
          const value = select.querySelector<HTMLElement>(".value")!;
          expect(
            value.scrollWidth <= value.clientWidth + 1 ||
              getComputedStyle(value).textOverflow === "ellipsis",
          ).toBe(true);
        }
        expect(trigger(m.pref_week_start()).textContent).toContain(
          m.pref_week_start_option_saturday(),
        );
        screen.unmount();
        host.remove();
      }
    }
  });

  it("is found by Settings search", async () => {
    const { searchSettings } = await import("../lib/settings-model");
    expect(
      searchSettings(m.pref_time_format()).some(
        (hit) => hit.id === "general.time-format" && hit.section === "general",
      ),
    ).toBe(true);
    expect(
      searchSettings(m.pref_week_start()).some(
        (hit) => hit.id === "general.week-start" && hit.section === "general",
      ),
    ).toBe(true);
  });
});
