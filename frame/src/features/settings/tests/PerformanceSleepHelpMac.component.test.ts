import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import * as m from "$shared/i18n/messages";
import PerformancePage from "../components/sections/PerformancePage.svelte";

// T-786: on macOS a tab shows asleep only once it is unloaded.
vi.mock("$shared/platform", () => ({ IS_MAC: true, IS_WINDOWS: false }));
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

test("on macOS the sleeping-tab texts say a sleeping tab reloads when you return", async () => {
  const screen = await render(PerformancePage);
  const text = screen.container.textContent ?? "";
  expect(text).toContain(m.pref_performance_sleep_help());
  expect(text).toContain(m.pref_performance_after_help());
  expect(text).toContain("They reload when you return.");
  expect(text).not.toContain(m.pref_performance_sleep_help_windows());
  expect(text).not.toContain(m.pref_performance_after_help_windows());
});
