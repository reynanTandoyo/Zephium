import "$styles/global.css";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { noRecurrence, type EventForm } from "$domain/calendar";
import EventEditor from "../components/EventEditor.svelte";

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

const baseForm: EventForm = {
  calendarId: "work-default",
  summary: "Standup",
  location: "",
  description: "",
  allDay: false,
  startDate: "2026-06-10",
  startTime: "09:00",
  endDate: "2026-06-10",
  endTime: "09:30",
  reminder: "",
  moreReminders: [],
  url: "",
  zone: null,
  recurrence: noRecurrence(),
};

const groupedCalendars = [
  { id: "work-default", name: "Default", accountLabel: "alice@work.example", color: "#3b82f6" },
  { id: "work-family", name: "Family", accountLabel: "alice@work.example", color: "#10b981" },
  { id: "home-default", name: "Default", accountLabel: "alice@home.example", color: "#f59e0b" },
  { id: "home-family", name: "Family", accountLabel: "alice@home.example", color: "#ef4444" },
];

afterEach(async () => {
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
  document.body.innerHTML = "";
});

describe("EventEditor calendar picker", () => {
  it("groups repeated calendar names under account headings with colour dots and saves to the chosen id", async () => {
    const onsave = vi.fn();
    const host = document.createElement("div");
    host.style.width = "320px";
    document.body.append(host);

    const { unmount } = await render(EventEditor, {
      target: host,
      props: {
        initial: baseForm,
        editing: false,
        scope: null,
        calendars: groupedCalendars,
        pending: false,
        fault: null,
        onsave,
        oncancel: vi.fn(),
      },
    });

    const trigger = host.querySelector<HTMLButtonElement>(
      `button.ui-select[aria-label="${m.calendar_field_calendar()}"]`,
    )!;
    const triggerDot = trigger.querySelector<HTMLElement>(".cal-dot")!;
    expect(triggerDot).not.toBeNull();
    expect(triggerDot.style.background).toContain("rgb(59, 130, 246)");

    await userEvent.click(trigger);

    const headings = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-heading"));
    expect(headings.map((h) => h.textContent?.trim())).toEqual([
      "alice@work.example",
      "alice@home.example",
    ]);

    const items = Array.from(document.querySelectorAll<HTMLElement>(".ui-menu-item"));
    expect(items.length).toBe(4);
    const secondDefault = items[2]!;
    expect(secondDefault.textContent?.trim()).toBe("Default");
    expect(secondDefault.querySelector<HTMLElement>(".cal-dot")?.style.background).toContain(
      "rgb(245, 158, 11)",
    );

    await userEvent.click(secondDefault);

    const saveBtn = host.querySelector<HTMLButtonElement>('button[type="submit"]')!;
    await userEvent.click(saveBtn);

    expect(onsave).toHaveBeenCalledTimes(1);
    expect(onsave.mock.calls[0]?.[0]).toBe("home-default");

    await unmount();
    host.remove();
  });

  it("keeps stable frame, keyboard navigation, dark/light themes, and long German/Russian names", async () => {
    const longCalendars = [
      {
        id: "de-cal",
        name: "Geschäftlicher Hauptkalender für Projektplanung und Termine",
        accountLabel: "geschaeftlich@unternehmen.example",
        color: "#3b82f6",
      },
      {
        id: "ru-cal",
        name: "Основной рабочий календарь для планирования встреч и задач",
        accountLabel: "rabochiy@organizatsiya.example",
        color: "#f59e0b",
      },
    ];

    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["de", "ru"] as const) {
        await applyLanguage(locale);

        const host = document.createElement("div");
        host.style.position = "fixed";
        host.style.top = "20px";
        host.style.left = "20px";
        host.style.width = "300px";
        const sibling = document.createElement("div");
        sibling.style.position = "fixed";
        sibling.style.top = "20px";
        sibling.style.left = "340px";
        sibling.textContent = "Neighbour";
        document.body.append(host, sibling);

        const onsave = vi.fn();
        const { unmount } = await render(EventEditor, {
          target: host,
          props: {
            initial: { ...baseForm, calendarId: "de-cal" },
            editing: false,
            scope: null,
            calendars: longCalendars,
            pending: false,
            fault: null,
            onsave,
            oncancel: vi.fn(),
          },
        });

        const trigger = host.querySelector<HTMLButtonElement>(
          `button.ui-select[aria-label="${m.calendar_field_calendar()}"]`,
        )!;
        const valueEl = trigger.querySelector<HTMLElement>(".value")!;

        const hostBefore = rect(host);
        const siblingBefore = rect(sibling);

        expect(rect(trigger).width).toBeLessThanOrEqual(rect(host).width + 0.5);
        expect(getComputedStyle(valueEl).textOverflow).toBe("ellipsis");

        trigger.focus();
        expect(document.activeElement).toBe(trigger);
        await userEvent.keyboard("{Enter}");
        expectSameRect(hostBefore, rect(host));
        expectSameRect(siblingBefore, rect(sibling));

        await userEvent.keyboard("{Escape}");
        await expect.poll(() => document.activeElement).toBe(trigger);

        await userEvent.keyboard("{Enter}{ArrowDown}{Enter}");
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
