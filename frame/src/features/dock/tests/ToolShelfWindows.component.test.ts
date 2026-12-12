import { expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { keymap } from "$domain/keymap";
import ToolShelf from "../components/ToolShelf.svelte";

const native = vi.hoisted(() => ({
  run: vi.fn(async () => ({ accepted: true, operation_id: null })),
}));

vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: native.run,
    profilesGet: async () => ({ status: "ok" as const, data: null }),
    settingGet: async () => null,
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: vi.fn(async () => undefined),
    // The keys Windows binds by default (crates/zephium-core/src/commands.rs).
    keymapEntries: async () =>
      [
        ["tool.ai", "Ctrl+E"],
        ["tool.notes", "Ctrl+Shift+E"],
        ["tool.tasks", "Ctrl+Shift+K"],
        ["tool.time", "Ctrl+Shift+U"],
        ["tool.history", "Ctrl+H"],
        ["tool.downloads", "Ctrl+J"],
        ["tool.bookmarks", "Ctrl+Shift+O"],
        ["browser.settings", "Ctrl+,"],
      ].map(([id, accelerator]) => ({
        id: id!,
        title: id!,
        group: "window" as const,
        accelerator: accelerator!,
        default_accelerator: accelerator!,
        customizable: true,
        customized: false,
      })),
  });
});

test("with no menu bar, the stack still ends at Settings; Help lives in Settings → About", async () => {
  await page.viewport(1200, 800);
  const screen = await render(ToolShelf);
  screen.container.style.paddingBlockStart = "480px";
  await screen.getByRole("button", { name: /^Tools/ }).click();
  const steps = [...screen.container.querySelectorAll<HTMLElement>(".shelf-item")].map((item) => [
    item.textContent?.trim(),
    Number(item.style.getPropertyValue("--step")),
  ]);
  expect(steps.at(-1)).toEqual(["Settings", 0]);
  expect(screen.getByRole("menuitem", { name: "Help" }).query()).toBeNull();
});

// Every row's key stays whole inside the stack, and the stack inside the
// column: at the default width the stack grows to its longest row, and in a
// larger type the name gives way before the key does (T-784).
test("every key is whole at the default sidebar width, and the name gives way first", async () => {
  await page.viewport(1200, 800);
  const fontSize = document.documentElement.dataset.fontSize;
  await keymap.init();
  try {
    const screen = await render(ToolShelf);
    screen.container.style.cssText =
      "padding-block-start:480px;inline-size:240px;--sidebar-width:240px";
    await screen.getByRole("button", { name: /^Tools/ }).click();
    const stack = screen.container.querySelector<HTMLElement>(".shelf-stack")!;
    await expect.poll(() => stack.inert).toBe(false);
    await expect
      .poll(() => screen.container.querySelectorAll(".shelf-keys").length)
      .toBeGreaterThanOrEqual(7);
    const bookmarks = screen.getByRole("menuitem", { name: /^Bookmarks/ }).element();
    expect(bookmarks.querySelector(".shelf-keys")?.textContent).toBe("Ctrl+Shift+O");

    const whole = () => {
      const edge = stack.getBoundingClientRect();
      const pad = Number.parseFloat(getComputedStyle(stack).paddingInlineEnd);
      return [...stack.querySelectorAll<HTMLElement>(".shelf-keys")].every((keys) => {
        const box = keys.getBoundingClientRect();
        return (
          keys.scrollWidth <= keys.clientWidth &&
          box.left >= edge.left &&
          box.right <= edge.right - pad + 0.5
        );
      });
    };
    const inColumn = () =>
      stack.getBoundingClientRect().width <= 240 - 8 + 0.5 &&
      stack.scrollWidth <= stack.clientWidth;

    expect(whole()).toBe(true);
    expect(inColumn()).toBe(true);
    const label = bookmarks.querySelector<HTMLElement>(".shelf-label")!;
    expect(label.scrollWidth).toBeLessThanOrEqual(label.clientWidth);

    // The largest type no longer fits the column: the name is cut, never the key.
    document.documentElement.dataset.fontSize = "18";
    await expect.poll(() => getComputedStyle(label).fontSize).toBe("18px");
    expect(whole()).toBe(true);
    expect(inColumn()).toBe(true);
    expect(getComputedStyle(label).textOverflow).toBe("ellipsis");
  } finally {
    if (fontSize === undefined) delete document.documentElement.dataset.fontSize;
    else document.documentElement.dataset.fontSize = fontSize;
    keymap.dispose();
  }
});
