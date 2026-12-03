import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { surface } from "$domain/surface";
import { preferences } from "$domain/preferences";
import ModeTabs from "../components/ModeTabs.svelte";
import ModeWord from "../components/ModeWord.svelte";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: async () => ({ accepted: true, operation_id: null }),
    settingGet: async () => null,
  });
});

afterEach(() => {
  delete document.documentElement.dataset.density;
  document.documentElement.style.removeProperty("--row-sidebar");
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

test("rail mode cells follow --row-sidebar across density variants (36px, 32px, 30px)", async () => {
  await surface.init();
  const screen = await render(ModeTabs, { compact: true });
  const modes = [...screen.container.querySelectorAll<HTMLElement>(".mode-switch .mode")];

  // Default (36px)
  for (const mode of modes) {
    const box = mode.getBoundingClientRect();
    expect(box.width).toBeCloseTo(36, 0);
    expect(box.height).toBeCloseTo(36, 0);
  }

  // Compact in density.css (30px)
  document.documentElement.dataset.density = "compact";
  for (const mode of modes) {
    const box = mode.getBoundingClientRect();
    expect(box.width).toBeCloseTo(30, 0);
    expect(box.height).toBeCloseTo(30, 0);
    const mark = mode.querySelector("svg")!.getBoundingClientRect();
    expect(mark.width).toBeCloseTo(16, 0);
    expect(mark.height).toBeCloseTo(16, 0);
  }

  // Compact sidebar override in browser.css (32px)
  document.documentElement.style.setProperty("--row-sidebar", "32px");
  for (const mode of modes) {
    const box = mode.getBoundingClientRect();
    expect(box.width).toBeCloseTo(32, 0);
    expect(box.height).toBeCloseTo(32, 0);
  }
});

test("unread Mail badge sits on the Mail cell's top-end corner", async () => {
  await surface.init();
  const screen = await render(ModeWord, { count: 7, badge: "7" });
  const mail = screen.getByRole("button", { name: /Mail.*7|7.*Mail/i }).element() as HTMLElement;
  const badge = mail.querySelector<HTMLElement>(".count")!;
  expect(badge).not.toBeNull();
  expect(badge.textContent).toBe("7");

  const cell = mail.getBoundingClientRect();
  await expect.poll(() => badge.getBoundingClientRect().top).toBeCloseTo(cell.top - 3, 0);
  await expect.poll(() => badge.getBoundingClientRect().right).toBeCloseTo(cell.right + 4, 0);
});
