import "$styles/global.css";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { CalendarAccountV1, CalendarV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";

const mockAccounts: CalendarAccountV1[] = [
  {
    id: "acc-1",
    name: "Work",
    kind: "caldav",
    server_url: "https://cal.example.com/dav",
    username: "me@example.com",
  },
];

const state = vi.hoisted(() => ({
  calendars: [] as CalendarV1[],
  visibilityCalls: [] as [string, boolean][],
  syncCalls: 0,
}));

vi.mock("$domain/calendar", async (importOriginal) => {
  const actual = await importOriginal<typeof import("$domain/calendar")>();
  return {
    ...actual,
    calendar: {
      accounts: () => mockAccounts,
      calendars: () => state.calendars,
      busy: () => null,
      signInFailed: () => [],
      setVisible: vi.fn(async (id: string, visible: boolean) => {
        state.visibilityCalls.push([id, visible]);
        return { ok: true as const };
      }),
      sync: vi.fn(async () => {
        state.syncCalls += 1;
        return { ok: true as const };
      }),
      refresh: vi.fn(async () => {}),
    },
  };
});

import CalendarList from "../components/CalendarList.svelte";

function rightClick(el: Element) {
  const box = el.getBoundingClientRect();
  el.dispatchEvent(
    new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: box.left + box.width / 2,
      clientY: box.top + box.height / 2,
    }),
  );
}

beforeEach(() => {
  state.calendars = [
    {
      id: "cal-1",
      account_id: "acc-1",
      url: "https://cal.example.com/dav/1/",
      name: "Team",
      color: "#3b82f6",
      visible: true,
      read_only: false,
    },
    {
      id: "cal-2",
      account_id: "acc-1",
      url: "https://cal.example.com/dav/2/",
      name: "Personal",
      color: "#10b981",
      visible: false,
      read_only: false,
    },
  ];
  state.visibilityCalls = [];
  state.syncCalls = 0;
});

afterEach(() => {
  document.body.innerHTML = "";
});

test("right-clicking a calendar shows the four quick actions and runs each one (T-906)", async () => {
  const onlook = vi.fn();
  const host = document.createElement("div");
  host.style.width = "240px";
  document.body.append(host);
  const screen = await render(CalendarList, { target: host, props: { onlook } });

  const teamRow = host.querySelector<HTMLLIElement>('li[data-calendar-id="cal-1"]')!;
  const personalRow = host.querySelector<HTMLLIElement>('li[data-calendar-id="cal-2"]')!;

  rightClick(teamRow);
  await expect
    .element(page.getByRole("menuitem", { name: m.calendar_menu_show_only() }))
    .toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: m.calendar_menu_hide() })).toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: m.calendar_menu_look() })).toBeVisible();
  await expect.element(page.getByRole("menuitem", { name: m.calendar_sync() })).toBeVisible();

  await page.getByRole("menuitem", { name: m.calendar_menu_hide() }).click();
  await vi.waitFor(() => expect(state.visibilityCalls).toEqual([["cal-1", false]]));

  state.visibilityCalls = [];
  rightClick(personalRow);
  await page.getByRole("menuitem", { name: m.calendar_menu_show_only() }).click();
  await vi.waitFor(() =>
    expect(state.visibilityCalls).toEqual([
      ["cal-1", false],
      ["cal-2", true],
    ]),
  );

  rightClick(teamRow);
  await page.getByRole("menuitem", { name: m.calendar_menu_look() }).click();
  expect(onlook).toHaveBeenCalledWith("cal-1");

  rightClick(teamRow);
  await page.getByRole("menuitem", { name: m.calendar_sync() }).click();
  expect(state.syncCalls).toBe(1);

  screen.unmount();
});
