import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { loadCalendarPage } from "$features/calendar";
import { loadSettingsNavigation } from "$features/settings";
import { SidebarSearch } from "$features/sidebar";
import { hideTooltip } from "$shared/ui/Tooltip";

const ok = <T>(data: T) => ({ status: "ok" as const, data });

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    calendarAccounts: async () => ok([]),
    calendarCalendars: async () => ok([]),
    calendarEvents: async () => ok({ occurrences: [], truncated: false }),
    calendarSync: async () => ok({ outcomes: [] }),
    calendarTakeOpenRequest: async () => ok(null),
  });
});

function rect(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

afterEach(async () => {
  vi.useRealTimers();
  hideTooltip();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

test("Calendar toolbar IconButton shows the shared tooltip on hover and focus without moving neighbours", async () => {
  const { default: CalendarPage } = await loadCalendarPage();
  const screen = await render(CalendarPage, {});
  const prevBtn = screen
    .getByRole("button", { name: "Previous" })
    .last()
    .element() as HTMLButtonElement;
  const nextBtn = screen
    .getByRole("button", { name: "Next" })
    .last()
    .element() as HTMLButtonElement;
  const prevBefore = rect(prevBtn);
  const nextBefore = rect(nextBtn);

  prevBtn.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
  await vi.waitFor(
    () => {
      const tip = document.querySelector('[role="tooltip"]') as HTMLElement | null;
      expect(tip?.hidden).toBe(false);
      expect(tip?.textContent).toContain("Previous");
    },
    { timeout: 1000 },
  );
  const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
  expect(rect(prevBtn)).toEqual(prevBefore);
  expect(rect(nextBtn)).toEqual(nextBefore);

  await userEvent.keyboard("{Escape}");
  expect(tip.hidden).toBe(true);

  // Keyboard focus-visible shows tooltip.
  prevBtn.focus();
  await userEvent.tab();
  expect(document.activeElement).toBe(nextBtn);
  await vi.waitFor(
    () => {
      const visible = document.querySelector('[role="tooltip"]') as HTMLElement | null;
      expect(visible?.hidden).toBe(false);
      expect(visible?.textContent).toContain("Next");
    },
    { timeout: 1000 },
  );
  await userEvent.keyboard("{Escape}");
  expect((document.querySelector('[role="tooltip"]') as HTMLElement).hidden).toBe(true);
});

test("Settings navigation IconButton shows the shared tooltip on hover without moving neighbours", async () => {
  const { default: SettingsNavigation } = await loadSettingsNavigation();
  const screen = await render(SettingsNavigation, {});
  const closeBtn = screen.container.querySelector("button.icon-button") as HTMLButtonElement;
  expect(closeBtn).not.toBeNull();
  const label = closeBtn.getAttribute("aria-label") ?? "";
  expect(label.length).toBeGreaterThan(0);
  const before = rect(closeBtn);

  vi.useFakeTimers();
  closeBtn.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
  vi.advanceTimersByTime(450);
  const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
  expect(tip.hidden).toBe(false);
  expect(tip.textContent).toContain(label);
  expect(rect(closeBtn)).toEqual(before);
});

test("Sidebar rail IconButton shows the shared tooltip on hover without moving neighbours", async () => {
  const screen = await render(SidebarSearch, {});
  const iconBtn = screen.container.querySelector("button.icon-button") as HTMLButtonElement;
  expect(iconBtn).not.toBeNull();
  const label = iconBtn.getAttribute("aria-label") ?? "";
  expect(label.length).toBeGreaterThan(0);
  const before = rect(iconBtn);

  vi.useFakeTimers();
  iconBtn.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
  vi.advanceTimersByTime(450);
  const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
  expect(tip.hidden).toBe(false);
  expect(tip.textContent).toContain(label);
  expect(rect(iconBtn)).toEqual(before);
});

for (const theme of ["dark", "light"] as const) {
  for (const locale of ["de", "ru"] as const) {
    test(`Calendar tooltip stays within bounds in ${locale} (${theme} theme)`, async () => {
      document.documentElement.dataset.theme = theme;
      await applyLanguage(locale);
      const { default: CalendarPage } = await loadCalendarPage();
      const screen = await render(CalendarPage, {});
      const prevBtn = screen.container.querySelector(
        "header.toolbar button.icon-button",
      ) as HTMLButtonElement;
      const label = prevBtn.getAttribute("aria-label") ?? "";
      const before = rect(prevBtn);

      prevBtn.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
      await vi.waitFor(
        () => {
          const tip = document.querySelector('[role="tooltip"]') as HTMLElement | null;
          expect(tip?.hidden).toBe(false);
          expect(tip?.textContent).toContain(label);
        },
        { timeout: 1000 },
      );
      const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
      expect(rect(tip).width).toBeLessThanOrEqual(280);
      expect(rect(prevBtn)).toEqual(before);
    });
  }
}
