import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MonthGrid from "../components/MonthGrid.svelte";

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

/** Four full weeks of June 2026, which begin on a Monday. */
const days = Array.from({ length: 28 }, (_, index) => new Date(2026, 5, 1 + index, 12));
const june = new Date(2026, 5, 1, 12);

async function mount(width = 900) {
  await page.viewport(1200, 900);
  const host = document.createElement("div");
  host.style.width = `${width}px`;
  host.style.height = "640px";
  document.body.append(host);
  const screen = await render(MonthGrid, {
    target: host,
    props: {
      days,
      month: june,
      events: [],
      writable: true,
      selected: null,
      onselect: () => {},
      oncreate: () => {},
      onmove: () => {},
      onopenday: () => {},
    },
  });
  await vi.waitFor(() => expect(host.querySelectorAll(".cell").length).toBe(days.length));
  const cells = () => [...host.querySelectorAll<HTMLElement>(".cell")];
  return { host, screen, cells };
}

/** Cells run Monday to Sunday, so index 5 is a Saturday and index 6 a Sunday. */
const isWeekend = (index: number) => index % 7 === 5 || index % 7 === 6;

beforeEach(() => {
  native.prefs.reset();
  native.prefs.values["calendar.work_days"] = "1,2,3,4,5";
  native.prefs.values["calendar.work_start"] = "09:00";
  native.prefs.values["calendar.work_end"] = "17:00";
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("Calendar month view: non-working days", () => {
  it("marks Saturday and Sunday cells as free by default", async () => {
    const { screen, cells } = await mount();
    cells().forEach((cell, index) => {
      expect(cell.hasAttribute("data-free"), `cell ${index}`).toBe(isWeekend(index));
    });
    screen.unmount();
  });

  it("follows a change of the working days", async () => {
    const { screen, cells } = await mount();
    native.prefs.values["calendar.work_days"] = "1,2,3,4,5,6";
    await vi.waitFor(() => expect(cells()[5]!.hasAttribute("data-free")).toBe(false));
    // Saturdays are working now; Sundays stay free.
    expect(cells()[6]!.hasAttribute("data-free")).toBe(true);
    screen.unmount();
  });

  it("dims the free cells without changing any cell's size", async () => {
    const { screen, cells } = await mount();
    const before = cells().map(rect);
    native.prefs.values["calendar.work_days"] = "1,2,3,4,5,6,7";
    await vi.waitFor(() => expect(cells()[6]!.hasAttribute("data-free")).toBe(false));
    cells()
      .map(rect)
      .forEach((after, i) => expectSameRect(before[i]!, after));

    native.prefs.values["calendar.work_days"] = "1,2,3,4,5";
    await vi.waitFor(() => expect(cells()[6]!.hasAttribute("data-free")).toBe(true));
    cells()
      .map(rect)
      .forEach((after, i) => expectSameRect(before[i]!, after));
    screen.unmount();
  });

  it("paints a darker background on free cells only", async () => {
    const { screen, cells } = await mount();
    expect(getComputedStyle(cells()[5]!).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
    expect(getComputedStyle(cells()[0]!).backgroundColor).toBe("rgba(0, 0, 0, 0)");
    screen.unmount();
  });

  it("keeps the number buttons reachable by keyboard", async () => {
    const { host, screen } = await mount();
    const numbers = () => [...host.querySelectorAll<HTMLButtonElement>(".cell .number")];
    expect(numbers().length).toBeGreaterThan(0);
    const saturday = numbers()[5]!;
    saturday.focus();
    expect(document.activeElement).toBe(saturday);
    await userEvent.keyboard("{Tab}");
    expect(host.contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(saturday);
    screen.unmount();
  });

  it("fits German and Russian at a narrow width, dark and light", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const { host, screen, cells } = await mount(420);
        const hostBox = rect(host);
        const last = rect(cells()[6]!);
        expect(last.x + last.width).toBeLessThanOrEqual(hostBox.x + hostBox.width + 0.5);
        expect(host.scrollWidth).toBeLessThanOrEqual(host.clientWidth + 1);
        screen.unmount();
        host.remove();
      }
    }
  });
});
