import { expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import { keymap } from "$domain/keymap";
import { applyLanguage } from "$shared/lib/locale.svelte";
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

// Every row's name and key stay whole inside the stack, and the stack inside
// the column, which it may not outgrow: the page is a native view over it.
// Where a name and its key cannot share a line, every row sets its key under
// its name; nothing is cut (T-784).
const LOCALES = [
  "en",
  "de",
  "es",
  "fr",
  "it",
  "ja",
  "ko",
  "pt-BR",
  "ru",
  "tr",
  "uk",
  "zh-CN",
  "zh-TW",
];

async function openShelf(width: number) {
  const screen = await render(ToolShelf);
  screen.container.style.cssText = `padding-block-start:520px;inline-size:${width}px;--sidebar-width:${width}px`;
  // The case's name is translated; it is the one button outside the stack.
  screen.container.querySelector<HTMLButtonElement>(".case")!.click();
  const stack = screen.container.querySelector<HTMLElement>(".shelf-stack")!;
  const shelf = screen.container.querySelector<HTMLElement>(".shelf")!;
  await expect.poll(() => stack.inert).toBe(false);
  await expect
    .poll(() => screen.container.querySelectorAll(".shelf-keys").length)
    .toBeGreaterThanOrEqual(7);
  return { screen, stack, shelf };
}

/** Every name and key shows in full, inside the stack's padding. */
function whole(stack: HTMLElement) {
  const edge = stack.getBoundingClientRect();
  const style = getComputedStyle(stack);
  const start = edge.left + Number.parseFloat(style.paddingInlineStart) - 0.5;
  const end = edge.right - Number.parseFloat(style.paddingInlineEnd) + 0.5;
  return [...stack.querySelectorAll<HTMLElement>(".shelf-label, .shelf-keys")].every((part) => {
    const box = part.getBoundingClientRect();
    return (
      part.scrollWidth <= part.clientWidth &&
      getComputedStyle(part).textOverflow !== "ellipsis" &&
      box.left >= start &&
      box.right <= end
    );
  });
}

const inColumn = (stack: HTMLElement, width: number) =>
  stack.getBoundingClientRect().width <= width - 8 + 0.5 && stack.scrollWidth <= stack.clientWidth;

/** The rows keep one height: a row without a key is not shorter. */
const oneRhythm = (stack: HTMLElement) =>
  new Set([...stack.querySelectorAll<HTMLElement>(".shelf-item")].map((row) => row.offsetHeight))
    .size === 1;

test("at the default width every name sits beside its whole key", async () => {
  await page.viewport(1200, 800);
  await keymap.init();
  try {
    const { screen, stack, shelf } = await openShelf(240);
    const bookmarks = screen.getByRole("menuitem", { name: /^Bookmarks/ }).element();
    expect(bookmarks.querySelector(".shelf-label")?.textContent).toBe("Bookmarks");
    expect(bookmarks.querySelector(".shelf-keys")?.textContent).toBe("Ctrl+Shift+O");
    await expect.poll(() => shelf.dataset.stacked).toBe("false");
    expect(whole(stack)).toBe(true);
    expect(inColumn(stack, 240)).toBe(true);
    // Side by side: the key's line is the name's line.
    const label = bookmarks.querySelector<HTMLElement>(".shelf-label")!.getBoundingClientRect();
    const keys = bookmarks.querySelector<HTMLElement>(".shelf-keys")!.getBoundingClientRect();
    expect(keys.left).toBeGreaterThan(label.right);
    expect(Math.abs(keys.bottom - label.bottom)).toBeLessThan(3);
  } finally {
    keymap.dispose();
  }
});

test("in every language, at the narrowest and the default width, no name or key is cut", async () => {
  await page.viewport(1200, 900);
  await keymap.init();
  try {
    for (const width of [180, 220]) {
      for (const locale of LOCALES) {
        await applyLanguage(locale);
        const { screen, stack, shelf } = await openShelf(width);
        await vi.waitFor(() => expect(whole(stack), `${locale} at ${width}`).toBe(true));
        expect(inColumn(stack, width), `${locale} at ${width}`).toBe(true);
        expect(oneRhythm(stack), `${locale} at ${width}`).toBe(true);
        if (shelf.dataset.stacked === "true") {
          // Stacked: every key starts at its name's edge, on the line below.
          for (const row of stack.querySelectorAll<HTMLElement>(".shelf-item")) {
            const label = row.querySelector<HTMLElement>(".shelf-label")!.getBoundingClientRect();
            const keys = row.querySelector<HTMLElement>(".shelf-keys")?.getBoundingClientRect();
            if (!keys) continue;
            expect(Math.abs(keys.left - label.left)).toBeLessThan(0.5);
            expect(keys.top).toBeGreaterThanOrEqual(label.bottom - 0.5);
          }
        }
        await screen.unmount();
      }
    }
    // The narrowest column cannot hold Ctrl+Shift+O beside a name.
    await applyLanguage("en");
    const { stack, shelf } = await openShelf(180);
    await expect.poll(() => shelf.dataset.stacked).toBe("true");
    expect(whole(stack)).toBe(true);
  } finally {
    await applyLanguage("en");
    keymap.dispose();
  }
});

test("the layout follows the column and the type size, and a name longer than the column wraps", async () => {
  await page.viewport(1200, 900);
  const fontSize = document.documentElement.dataset.fontSize;
  await keymap.init();
  try {
    await applyLanguage("uk");
    const { screen, stack, shelf } = await openShelf(320);
    await expect.poll(() => shelf.dataset.stacked).toBe("false");
    expect(whole(stack)).toBe(true);

    // The column narrows under the open stack: it stacks without a cut.
    screen.container.style.setProperty("--sidebar-width", "180px");
    screen.container.style.inlineSize = "180px";
    await expect.poll(() => shelf.dataset.stacked).toBe("true");
    expect(whole(stack)).toBe(true);
    expect(inColumn(stack, 180)).toBe(true);

    // The largest type in the narrowest column: names wrap, never cut.
    document.documentElement.dataset.fontSize = "18";
    const label = stack.querySelector<HTMLElement>(".shelf-label")!;
    await expect.poll(() => getComputedStyle(label).fontSize).toBe("18px");
    await expect.poll(() => whole(stack)).toBe(true);
    expect(inColumn(stack, 180)).toBe(true);
  } finally {
    if (fontSize === undefined) delete document.documentElement.dataset.fontSize;
    else document.documentElement.dataset.fontSize = fontSize;
    await applyLanguage("en");
    keymap.dispose();
  }
});
