import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";

const mockAccounts = [
  { id: "acc-1", name: "reynanhenry@gmail.com" },
  { id: "acc-2", name: "work@company.example" },
];

const mockCalendars = [
  {
    id: "cal-1",
    account_id: "acc-1",
    name: "Hauptkalender für gemeinsame Familienplanung und Termine",
    color: "#3b82f6",
    visible: true,
    read_only: false,
  },
  {
    id: "cal-2",
    account_id: "acc-1",
    name: "Праздничный календарь государственных и корпоративных выходных",
    color: "#10b981",
    visible: true,
    read_only: true,
  },
  {
    id: "cal-3",
    account_id: "acc-2",
    name: "Team Calendar",
    color: "#f59e0b",
    visible: true,
    read_only: true,
  },
];

vi.mock("$domain/calendar", async (importOriginal) => {
  const actual = await importOriginal<typeof import("$domain/calendar")>();
  return {
    ...actual,
    calendar: {
      accounts: () => mockAccounts,
      calendars: () => mockCalendars,
      busy: () => null,
      signInFailed: () => [],
      setVisible: vi.fn(async () => ({ ok: true })),
    },
  };
});

import { calendarFold } from "$domain/calendar";
import CalendarList from "../components/CalendarList.svelte";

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

beforeEach(() => {
  localStorage.removeItem("zephium.calendar.accounts.v1");
  calendarFold.collapsed.clear();
});

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
  localStorage.removeItem("zephium.calendar.accounts.v1");
  calendarFold.collapsed.clear();
});

describe("CalendarList fold and read-only lock", () => {
  it("folds and unfolds only the clicked account, remembers state across remount, and keeps container width stable", async () => {
    const host = document.createElement("div");
    host.style.width = "220px";
    document.body.append(host);

    const first = await render(CalendarList, { target: host });
    const section = host.querySelector<HTMLElement>("section.calendars")!;
    const toggles = Array.from(host.querySelectorAll<HTMLButtonElement>("button.account-toggle"));
    expect(toggles).toHaveLength(2);
    const toggle0 = toggles[0]!;
    const toggle1 = toggles[1]!;
    expect(toggle0.getAttribute("aria-expanded")).toBe("true");
    expect(toggle1.getAttribute("aria-expanded")).toBe("true");

    const list1 = document.getElementById(toggle0.getAttribute("aria-controls")!)!;
    const list2 = document.getElementById(toggle1.getAttribute("aria-controls")!)!;
    expect(list1.hidden).toBe(false);
    expect(list2.hidden).toBe(false);

    const beforeToggle = rect(toggle0);
    const beforeSectionWidth = rect(section).width;

    await userEvent.click(toggle0);

    expect(toggle0.getAttribute("aria-expanded")).toBe("false");
    expect(toggle1.getAttribute("aria-expanded")).toBe("true");
    expect(list1.hidden).toBe(true);
    expect(list2.hidden).toBe(false);
    expectSameRect(beforeToggle, rect(toggle0));
    expect(Math.abs(rect(section).width - beforeSectionWidth)).toBeLessThanOrEqual(0.5);

    first.unmount();

    const second = await render(CalendarList, { target: host });
    const remountedToggles = Array.from(
      host.querySelectorAll<HTMLButtonElement>("button.account-toggle"),
    );
    const remounted0 = remountedToggles[0]!;
    const remounted1 = remountedToggles[1]!;
    expect(remounted0.getAttribute("aria-expanded")).toBe("false");
    expect(remounted1.getAttribute("aria-expanded")).toBe("true");
    const remountedList1 = document.getElementById(remounted0.getAttribute("aria-controls")!)!;
    expect(remountedList1.hidden).toBe(true);
    second.unmount();
  });

  it("shows a fixed-width lock icon with accessible name Read only and keeps ellipsis on long German and Russian names in dark and light themes", async () => {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const lang of ["de", "ru"] as const) {
        await applyLanguage(lang);
        const host = document.createElement("div");
        host.style.width = "210px";
        document.body.append(host);

        const { unmount } = await render(CalendarList, { target: host });
        const hostBox = rect(host);
        const locks = Array.from(host.querySelectorAll<HTMLElement>(".lock"));
        expect(locks).toHaveLength(2);
        for (const lock of locks) {
          expect(lock.textContent?.trim()).toBe(m.calendar_read_only());
          const lockBox = rect(lock);
          expect(Math.abs(lockBox.width - 16)).toBeLessThanOrEqual(0.5);
          expect(lockBox.x + lockBox.width).toBeLessThanOrEqual(hostBox.x + hostBox.width + 0.5);
        }

        const names = Array.from(host.querySelectorAll<HTMLElement>(".name"));
        for (const name of names) {
          const style = getComputedStyle(name);
          expect(style.textOverflow).toBe("ellipsis");
          expect(style.overflowX).toBe("hidden");
          const nameBox = rect(name);
          expect(nameBox.x + nameBox.width).toBeLessThanOrEqual(hostBox.x + hostBox.width + 0.5);
        }

        unmount();
        host.remove();
      }
    }
  });

  it("operates account folding with keyboard only and keeps focus on the toggle button", async () => {
    const host = document.createElement("div");
    host.style.width = "220px";
    document.body.append(host);

    const { unmount } = await render(CalendarList, { target: host });
    const firstToggle = host.querySelector<HTMLButtonElement>("button.account-toggle")!;
    firstToggle.focus();
    expect(document.activeElement).toBe(firstToggle);

    await userEvent.keyboard("{Enter}");
    expect(firstToggle.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(firstToggle);

    await userEvent.keyboard(" ");
    expect(firstToggle.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(firstToggle);

    unmount();
  });
});
