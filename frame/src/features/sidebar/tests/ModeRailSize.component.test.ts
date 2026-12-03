import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { surface } from "$domain/surface";
import { preferences } from "$domain/preferences";
import ModeTabs from "../components/ModeTabs.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
  });
});

afterEach(() => {
  surface.dispose();
  preferences.dispose();
});

// The rail's four modes are as big as a tab's tile in the rail, and their marks
// as big as a tab's mark, so the column reads as one set of equal cells.
test("each mode in the rail is as big as a rail tab and its mark is 16px", async () => {
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  const modes = [...screen.container.querySelectorAll<HTMLElement>(".mode-switch .mode")];
  expect(modes.length).toBeGreaterThanOrEqual(2);
  const tile = parseFloat(
    getComputedStyle(document.documentElement).getPropertyValue("--row-sidebar"),
  );
  expect(tile).toBeGreaterThan(24);
  for (const mode of modes) {
    const box = mode.getBoundingClientRect();
    expect(box.width).toBeCloseTo(tile, 0);
    expect(box.height).toBeCloseTo(tile, 0);
    const mark = mode.querySelector("svg")!.getBoundingClientRect();
    expect(mark.width).toBeCloseTo(16, 0);
    expect(mark.height).toBeCloseTo(16, 0);
  }
  // The cells are stacked with no gap between them.
  const tops = modes.map((mode) => mode.getBoundingClientRect().top);
  for (let at = 1; at < tops.length; at++) {
    expect(tops[at]! - tops[at - 1]!).toBeCloseTo(tile, 0);
  }
});
