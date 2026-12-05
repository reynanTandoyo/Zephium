import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarOccurrenceV1, CalendarV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import CalendarPage from "../components/CalendarPage.svelte";

const native = vi.hoisted(() => ({
  accounts: [] as CalendarAccountV1[],
  calendars: [] as CalendarV1[],
  events: [] as CalendarOccurrenceV1[],
  setVisible: vi.fn(),
}));

const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok(native.accounts),
    calendarCalendars: async () => ok(native.calendars),
    calendarEvents: async () => ok({ occurrences: native.events, truncated: false }),
    calendarSetVisible: async (id: string, visible: boolean) => {
      native.setVisible(id, visible);
      const entry = native.calendars.find((c) => c.id === id);
      if (entry) entry.visible = visible;
      return ok(null);
    },
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
  });
});

function rect(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

function seed(calNames: [string, string] = ["Work", "Personal"]) {
  native.accounts = [
    {
      id: "a1",
      kind: "caldav",
      name: "Work Account",
      server_url: "https://cal.example.com/dav",
      username: "alex@example.com",
      oauth: null,
    },
    {
      id: "a2",
      kind: "google",
      name: "Personal Google",
      server_url: "https://www.googleapis.com/calendar/v3",
      username: "alex.personal@gmail.com",
      oauth: { client_id: "g-client", tenant: null },
    },
  ];
  native.calendars = [
    {
      id: "c1",
      account_id: "a1",
      name: calNames[0],
      url: "https://cal.example.com/dav/work",
      color: "#2563eb",
      visible: true,
      read_only: false,
    },
    {
      id: "c2",
      account_id: "a2",
      name: calNames[1],
      url: "https://www.googleapis.com/calendar/v3/calendars/personal",
      color: "#16a34a",
      visible: true,
      read_only: false,
    },
  ];
  native.events = [];
}

afterEach(async () => {
  native.setVisible.mockReset();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

test("Calendar sidebar omits the bottom address strip and Accounts buttons and keeps stable geometry", async () => {
  seed();
  const screen = await render(CalendarPage, { onopenaccounts: vi.fn() });
  const sidebar = screen.container.querySelector("aside.sidebar")!;
  await expect.element(screen.getByRole("checkbox", { name: "Work" })).toBeVisible();

  // No address strip and no Accounts button in the sidebar.
  expect(sidebar.textContent).not.toContain("alex@example.com");
  expect(sidebar.textContent).not.toContain("alex.personal@gmail.com");
  expect(sidebar.querySelector(".side-actions")).toBeNull();
  expect(sidebar.querySelector(".account-strip")).toBeNull();
  expect(screen.getByRole("button", { name: "Accounts" }).query()).toBeNull();

  // Stable frame: sidebar stays 232px; MiniMonth and CalendarList keep their rects across toggle.
  const mini = sidebar.querySelector(".mini")!;
  const list = sidebar.querySelector(".calendars, ul") ?? sidebar.children[1]!;
  const sidebarBefore = rect(sidebar);
  const miniBefore = rect(mini);
  const listBefore = rect(list);
  expect(Math.round(sidebarBefore.width)).toBe(232);

  // Keyboard reaches the calendar checkbox and toggles it without shifting neighbours.
  const firstCheck = screen.getByRole("checkbox", { name: "Work" }).element() as HTMLInputElement;
  firstCheck.focus();
  await expect.element(screen.getByRole("checkbox", { name: "Work" })).toHaveFocus();
  await userEvent.keyboard(" ");
  await vi.waitFor(() => expect(native.setVisible).toHaveBeenCalledWith("c1", false));

  expect(rect(sidebar)).toEqual(sidebarBefore);
  expect(rect(mini)).toEqual(miniBefore);
  expect(rect(list)).toEqual(listBefore);
});

for (const theme of ["dark", "light"] as const) {
  for (const locale of ["de", "ru"] as const) {
    test(`Calendar sidebar stays stable in ${locale} (${theme} theme) with long calendar names`, async () => {
      document.documentElement.dataset.theme = theme;
      await applyLanguage(locale);
      const longNames: [string, string] =
        locale === "de"
          ? [
              "Projektbesprechungen und Quartalsplanung",
              "Persoenliche Termine und Familienkalender",
            ]
          : ["Рабочие встречи и квартальное планирование", "Личные события и семейный календарь"];
      seed(longNames);
      const screen = await render(CalendarPage, { onopenaccounts: vi.fn() });
      const sidebar = screen.container.querySelector("aside.sidebar")!;
      await expect.element(screen.getByRole("checkbox", { name: longNames[0] })).toBeVisible();

      expect(sidebar.querySelector(".side-actions")).toBeNull();
      expect(sidebar.textContent).not.toContain("alex@example.com");

      const sidebarRect = rect(sidebar);
      const main = screen.container.querySelector(".main")!;
      const mainRect = rect(main);
      expect(Math.round(sidebarRect.width)).toBe(232);
      expect(mainRect.x).toBeGreaterThanOrEqual(sidebarRect.x + sidebarRect.width - 1);
      expect(sidebar.scrollWidth).toBeLessThanOrEqual(Math.ceil(sidebarRect.width) + 1);
      for (const el of sidebar.querySelectorAll(".calendars h3, .calendars .name")) {
        const r = el.getBoundingClientRect();
        expect(r.right).toBeLessThanOrEqual(sidebarRect.x + sidebarRect.width + 1);
      }
    });
  }
}
