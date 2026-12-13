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

// Every row is one line: its name at the start, its key right-aligned at the
// end, inside a stack that may not outgrow the column (the page is a native
// view over it). Where a name does not fit only the name is cut, with an
// ellipsis; the key never is (T-822).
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
  await expect.poll(() => stack.inert).toBe(false);
  await expect
    .poll(() => screen.container.querySelectorAll(".shelf-keys").length)
    .toBeGreaterThanOrEqual(7);
  return { screen, stack };
}

const rows = (stack: HTMLElement) => [...stack.querySelectorAll<HTMLElement>(".shelf-item")];
const labelOf = (row: HTMLElement) => row.querySelector<HTMLElement>(".shelf-label")!;
const keysOf = (row: HTMLElement) => row.querySelector<HTMLElement>(".shelf-keys");

/** Every key shows in full, inside the stack's padding. */
function keysWhole(stack: HTMLElement) {
  const edge = stack.getBoundingClientRect();
  const style = getComputedStyle(stack);
  const start = edge.left + Number.parseFloat(style.paddingInlineStart) - 0.5;
  const end = edge.right - Number.parseFloat(style.paddingInlineEnd) + 0.5;
  return rows(stack).every((row) => {
    const keys = keysOf(row);
    if (!keys) return true;
    const box = keys.getBoundingClientRect();
    return (
      keys.scrollWidth <= keys.clientWidth &&
      getComputedStyle(keys).textOverflow !== "ellipsis" &&
      box.left >= start &&
      box.right <= end
    );
  });
}

/** Every name shows in full: nothing is cut or ellipsised. */
const labelsWhole = (stack: HTMLElement) =>
  rows(stack).every((row) => {
    const label = labelOf(row);
    return label.scrollWidth <= label.clientWidth;
  });

/** Each row is one line: its key on its name's line, clear of it, at the end. */
const oneLine = (stack: HTMLElement) =>
  rows(stack).every((row) => {
    const keys = keysOf(row);
    if (!keys) return true;
    const label = labelOf(row).getBoundingClientRect();
    const key = keys.getBoundingClientRect();
    return Math.abs(key.bottom - label.bottom) < 3 && key.left > label.right;
  });

const inColumn = (stack: HTMLElement, width: number) =>
  stack.getBoundingClientRect().width <= width - 8 + 0.5 && stack.scrollWidth <= stack.clientWidth;

/** The rows keep one height: a row without a key is not shorter. */
const oneRhythm = (stack: HTMLElement) =>
  new Set(rows(stack).map((row) => row.offsetHeight)).size === 1;

test("at the default widths every row is one line, name left and whole key right", async () => {
  await page.viewport(1200, 800);
  await keymap.init();
  try {
    for (const width of [240, 220]) {
      const { screen, stack } = await openShelf(width);
      const bookmarks = screen
        .getByRole("menuitem", { name: /^Bookmarks/ })
        .element() as HTMLElement;
      expect(labelOf(bookmarks).textContent).toBe("Bookmarks");
      expect(keysOf(bookmarks)?.textContent).toBe("Ctrl+Shift+O");
      await vi.waitFor(() => expect(oneLine(stack), `one line at ${width}`).toBe(true));
      expect(labelsWhole(stack), `names whole at ${width}`).toBe(true);
      expect(keysWhole(stack), `keys whole at ${width}`).toBe(true);
      expect(inColumn(stack, width), `in column at ${width}`).toBe(true);
      expect(oneRhythm(stack), `one height at ${width}`).toBe(true);
      await screen.unmount();
    }
  } finally {
    keymap.dispose();
  }
});

test("in every language, at the narrowest and the default width, only a name is ever cut", async () => {
  await page.viewport(1200, 900);
  await keymap.init();
  try {
    for (const width of [180, 220]) {
      for (const locale of LOCALES) {
        const where = `${locale} at ${width}`;
        await applyLanguage(locale);
        const { screen, stack } = await openShelf(width);
        await vi.waitFor(() => expect(keysWhole(stack), where).toBe(true));
        expect(oneLine(stack), where).toBe(true);
        expect(inColumn(stack, width), where).toBe(true);
        expect(oneRhythm(stack), where).toBe(true);
        for (const row of rows(stack)) {
          const label = labelOf(row);
          // A cut name says so with an ellipsis, and the tooltip has it whole.
          if (label.scrollWidth > label.clientWidth) {
            expect(getComputedStyle(label).textOverflow, where).toBe("ellipsis");
            expect(row.title, where).toContain(label.textContent ?? "");
          }
        }
        await screen.unmount();
      }
    }
  } finally {
    await applyLanguage("en");
    keymap.dispose();
  }
});

test("the largest type in the narrowest column still gives one line per row", async () => {
  await page.viewport(1200, 900);
  const fontSize = document.documentElement.dataset.fontSize;
  await keymap.init();
  try {
    document.documentElement.dataset.fontSize = "18";
    const { stack } = await openShelf(180);
    const label = stack.querySelector<HTMLElement>(".shelf-label")!;
    await expect.poll(() => getComputedStyle(label).fontSize).toBe("18px");
    await vi.waitFor(() => expect(oneLine(stack)).toBe(true));
    expect(keysWhole(stack)).toBe(true);
    expect(inColumn(stack, 180)).toBe(true);
    expect(oneRhythm(stack)).toBe(true);
  } finally {
    if (fontSize === undefined) delete document.documentElement.dataset.fontSize;
    else document.documentElement.dataset.fontSize = fontSize;
    keymap.dispose();
  }
});
