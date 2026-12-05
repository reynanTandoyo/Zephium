import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import MiniMonth from "../components/MiniMonth.svelte";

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

afterEach(async () => {
  document.documentElement.dir = "ltr";
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("MiniMonth constant height", () => {
  it("keeps identical height and sibling position across 24 months for Sunday-first, Monday-first, and RTL", async () => {
    for (const cfg of [
      { firstDay: 0, dir: "ltr" as const },
      { firstDay: 1, dir: "ltr" as const },
      { firstDay: 0, dir: "rtl" as const },
    ]) {
      document.documentElement.dir = cfg.dir;
      const column = document.createElement("div");
      column.style.width = "220px";
      column.style.display = "grid";
      column.style.gap = "12px";
      const miniHost = document.createElement("div");
      const below = document.createElement("div");
      below.textContent = "Calendars list";
      below.style.height = "40px";
      column.append(miniHost, below);
      document.body.append(column);

      const { unmount } = await render(MiniMonth, {
        target: miniHost,
        props: {
          anchor: new Date(2026, 0, 15),
          view: "week",
          firstDay: cfg.firstDay,
          onpick: vi.fn(),
        },
      });

      const section = miniHost.querySelector<HTMLElement>("section.mini")!;
      const nextBtn = miniHost.querySelector<HTMLButtonElement>(
        `button[aria-label="${m.calendar_next()}"]`,
      )!;

      const baseSection = rect(section);
      const baseBelow = rect(below);
      expect(miniHost.querySelectorAll("button.day").length).toBe(42);

      for (let step = 0; step < 24; step++) {
        await userEvent.click(nextBtn);
        expect(miniHost.querySelectorAll("button.day").length).toBe(42);
        expectSameRect(baseSection, rect(section));
        expectSameRect(baseBelow, rect(below));
      }

      await unmount();
      column.remove();
    }
  });

  it("handles dark/light themes, de/ru locales without overflow, and keyboard operation", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);

        const column = document.createElement("div");
        column.style.width = "220px";
        column.style.display = "grid";
        column.style.gap = "12px";
        const miniHost = document.createElement("div");
        const below = document.createElement("div");
        below.textContent = "Calendars";
        column.append(miniHost, below);
        document.body.append(column);

        const onpick = vi.fn();
        const { unmount } = await render(MiniMonth, {
          target: miniHost,
          props: {
            anchor: new Date(2027, 4, 15),
            view: "month",
            firstDay: 1,
            onpick,
          },
        });

        const section = miniHost.querySelector<HTMLElement>("section.mini")!;
        const nextBtn = miniHost.querySelector<HTMLButtonElement>(
          `button[aria-label="${m.calendar_next()}"]`,
        )!;

        const baseSection = rect(section);
        const baseBelow = rect(below);
        expect(rect(section).width).toBeLessThanOrEqual(rect(column).width + 0.5);

        nextBtn.focus();
        expect(document.activeElement).toBe(nextBtn);
        await userEvent.keyboard("{Enter}");
        expectSameRect(baseSection, rect(section));
        expectSameRect(baseBelow, rect(below));

        const currentFirstDayBtn = miniHost.querySelector<HTMLButtonElement>("button.day")!;
        currentFirstDayBtn.focus();
        expect(document.activeElement).toBe(currentFirstDayBtn);
        await userEvent.keyboard("{Enter}");
        expect(onpick).toHaveBeenCalledTimes(1);

        await unmount();
        column.remove();
      }
    }
  });
});
