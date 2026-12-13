import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import * as m from "$shared/i18n/messages";
import PerformancePage from "../components/sections/PerformancePage.svelte";

// T-786 (DEC-080): on Windows a sleeping tab is frozen in place.
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$domain/preferences", () => ({
  preferences: {
    value: (key: string) =>
      ({
        "performance.sleep": "true",
        "performance.after": "15",
        "performance.memory": "balanced",
        "performance.exceptions": "",
      })[key],
    saving: () => false,
    saveFailed: () => false,
    set: vi.fn().mockResolvedValue(undefined),
  },
}));

test("on Windows the sleeping-tab texts say a tab is frozen and keeps its typed text", async () => {
  const screen = await render(PerformancePage);
  const text = screen.container.textContent ?? "";
  expect(text).toContain(m.pref_performance_sleep_help_windows());
  expect(text).toContain(m.pref_performance_after_help_windows());
  expect(text).toContain("A sleeping tab is frozen as you left it");
  expect(text).toContain("Tabs with unsaved input are frozen, not reloaded, so they keep it.");
  // Neither claim holds for a frozen tab.
  expect(text).not.toContain("They reload when you return.");
  expect(text).not.toContain("holding unsaved input never sleep");
});
