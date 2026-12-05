import "$styles/global.css";
import { createRawSnippet, tick } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import DueMenu from "../components/DueMenu.svelte";
import { monthGrid } from "../lib/task-calendar";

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

function makeTrigger() {
  return createRawSnippet<[{ props: Record<string, unknown> }]>((getArgs) => ({
    render: () => `<button type="button" class="test-due-trigger">Schedule</button>`,
    setup: (el) => {
      const { props } = getArgs();
      for (const [k, v] of Object.entries(props)) {
        if (k.startsWith("on") && typeof v === "function") {
          el.addEventListener(k.slice(2).toLowerCase(), v as EventListener);
        } else if (v !== undefined && v !== false) {
          el.setAttribute(k, v === true ? "" : String(v));
        }
      }
    },
  }));
}

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("DueMenu month grid constant height", () => {
  it("always produces 6 rows for 24 months with Sunday and Monday starts and keeps menu height constant", async () => {
    for (const startsOn of [0, 1]) {
      for (let offset = 0; offset < 24; offset++) {
        const year = 2026 + Math.floor(offset / 12);
        const month = offset % 12;
        const grid = monthGrid(year, month, startsOn);
        expect(grid).toHaveLength(6);
        expect(grid.every((week) => week.length === 7)).toBe(true);
      }
    }

    const host = document.createElement("div");
    host.style.position = "fixed";
    host.style.top = "20px";
    host.style.left = "320px";
    const sibling = document.createElement("div");
    sibling.style.position = "fixed";
    sibling.style.top = "80px";
    sibling.style.left = "20px";
    sibling.textContent = "Neighbour";
    document.body.append(host, sibling);

    const { unmount } = await render(DueMenu, {
      target: host,
      props: {
        due: null,
        today: "2026-01-15",
        label: "Due date",
        trigger: makeTrigger(),
        onselect: vi.fn(),
      },
    });

    const trigger = host.querySelector<HTMLButtonElement>("button.test-due-trigger")!;
    const hostBefore = rect(host);
    const siblingBefore = rect(sibling);

    await userEvent.click(trigger);

    const menu = document.querySelector<HTMLElement>(".due-menu")!;
    expect(menu).not.toBeNull();
    const nextBtn = menu.querySelector<HTMLButtonElement>(
      `button[aria-label="${m.task_due_next_month()}"]`,
    )!;

    const baseMenuHeight = rect(menu).height;
    expect(menu.querySelectorAll(".due-week").length).toBe(6);

    for (let step = 0; step < 24; step++) {
      nextBtn.click();
      await tick();
      expect(menu.querySelectorAll(".due-week").length).toBe(6);
      expect(Math.abs(rect(menu).height - baseMenuHeight)).toBeLessThanOrEqual(0.5);
      expectSameRect(hostBefore, rect(host));
      expectSameRect(siblingBefore, rect(sibling));
    }

    await userEvent.keyboard("{Escape}");
    await expect.poll(() => document.querySelector(".due-menu")).toBeNull();
    expectSameRect(hostBefore, rect(host));
    expectSameRect(siblingBefore, rect(sibling));

    await unmount();
    host.remove();
    sibling.remove();
  });

  it("handles dark/light themes, de/ru locales, and keyboard open/Escape focus return", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);

        const host = document.createElement("div");
        host.style.position = "fixed";
        host.style.top = "20px";
        host.style.left = "320px";
        const sibling = document.createElement("div");
        sibling.style.position = "fixed";
        sibling.style.top = "80px";
        sibling.style.left = "20px";
        sibling.textContent = "Neighbour";
        document.body.append(host, sibling);

        const { unmount } = await render(DueMenu, {
          target: host,
          props: {
            due: "2026-06-15",
            today: "2026-06-10",
            label: "Due date",
            trigger: makeTrigger(),
            onselect: vi.fn(),
          },
        });

        const trigger = host.querySelector<HTMLButtonElement>("button.test-due-trigger")!;
        const hostBefore = rect(host);
        const siblingBefore = rect(sibling);

        trigger.focus();
        expect(document.activeElement).toBe(trigger);
        await userEvent.keyboard("{Enter}");

        const menu = document.querySelector<HTMLElement>(".due-menu")!;
        expect(menu).not.toBeNull();
        expect(menu.querySelectorAll(".due-week").length).toBe(6);
        expectSameRect(hostBefore, rect(host));
        expectSameRect(siblingBefore, rect(sibling));

        await userEvent.keyboard("{Escape}");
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
