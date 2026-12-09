import { afterEach, describe, expect, test } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { applyLanguage } from "$shared/lib/locale.svelte";
import MenuHost from "./MenuHost.svelte";

// T-425: every row of a tool panel's More menu is one left-aligned line in the
// same column, the menu stays inside its panel and rows light up on hover and
// on keyboard focus like the profile menu's rows.
const LABELS = {
  en: {
    styles: "Page styles of this site",
    models: "Models",
    remove: "Delete conversation",
  },
  de: {
    styles: "Seitenstile dieser Website und aller ihrer Unterseiten",
    models: "Modelle",
    remove: "Unterhaltung endgültig löschen",
  },
  ru: {
    styles: "Стили страниц этого сайта и всех его подразделов",
    models: "Модели",
    remove: "Удалить разговор без возможности восстановления",
  },
} as const;

afterEach(async () => {
  await cleanup();
  delete document.documentElement.dataset.theme;
  await applyLanguage("en");
});

const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};
const settle = () => new Promise((resolve) => setTimeout(resolve, 350));

async function open(language: keyof typeof LABELS, theme: string, width = 372) {
  document.documentElement.dataset.theme = theme;
  await applyLanguage(language);
  await page.viewport(900, 700);
  const screen = await render(MenuHost, { labels: LABELS[language], width });
  const trigger = screen.container.querySelector<HTMLButtonElement>(".tool-overflow")!;
  const aside = screen.container.querySelector<HTMLElement>(".host")!;
  const header = screen.container.querySelector<HTMLElement>(".shared-tool-header")!;
  const content = screen.container.querySelector<HTMLElement>(".shared-tool-content")!;
  const before = { header: rect(header), content: rect(content), aside: rect(aside) };
  await userEvent.click(trigger);
  await settle();
  const menu = screen.container.querySelector<HTMLElement>(".tool-more")!;
  const rows = [...menu.querySelectorAll<HTMLElement>(".ui-menu-item")];
  return { screen, trigger, aside, header, content, before, menu, rows };
}

for (const theme of ["light", "dark"]) {
  for (const language of ["en", "de", "ru"] as const) {
    describe(`${theme}, ${language}`, () => {
      test("rows share one left-aligned single-line style inside the panel", async () => {
        const { aside, menu, rows } = await open(language, theme);
        expect(rows.length).toBeGreaterThanOrEqual(3);
        const first = rect(rows[0]!);
        const lineHeight = Math.min(...rows.map((row) => rect(row).height));
        for (const row of rows) {
          const box = rect(row);
          // Same column, same width, one line each.
          expect(box.x).toBeCloseTo(first.x, 0);
          expect(box.width).toBeCloseTo(first.width, 0);
          expect(box.height).toBeCloseTo(lineHeight, 0);
          const label = [...row.querySelectorAll<HTMLElement>("span")].find(
            (span) => !span.classList.contains("ui-menu-icon") && !span.className.includes("hint"),
          )!;
          const style = getComputedStyle(label);
          expect(["start", "left"]).toContain(style.textAlign);
          expect(style.whiteSpace).toBe("nowrap");
          // The text is whole or ends in an ellipsis inside its own box.
          if (label.scrollWidth > label.clientWidth) expect(style.textOverflow).toBe("ellipsis");
          expect(rect(label).x + rect(label).width).toBeLessThanOrEqual(box.x + box.width + 0.5);
        }
        const icons = rows.map((row) => row.querySelector(".ui-menu-icon")).filter(Boolean);
        for (const icon of icons) expect(rect(icon!).x).toBeCloseTo(rect(icons[0]!).x, 0);
        const labelX = rows.map((row) => rect(row.querySelector("span:not(.ui-menu-icon)")!).x);
        for (const x of labelX) expect(x).toBeCloseTo(labelX[0]!, 0);
        // Inside the panel it opened from.
        const panel = rect(aside);
        const box = rect(menu);
        expect(box.x).toBeGreaterThanOrEqual(panel.x);
        expect(box.x + box.width).toBeLessThanOrEqual(panel.x + panel.width);
        expect(box.width).toBeGreaterThanOrEqual(208 - 1);
        expect(box.width).toBeLessThanOrEqual(280 + 1);
      });

      test("opening the menu moves nothing around it", async () => {
        const { header, content, aside, before } = await open(language, theme);
        expect(rect(header)).toEqual(before.header);
        expect(rect(content)).toEqual(before.content);
        expect(rect(aside)).toEqual(before.aside);
      });

      test("hover and keyboard focus light a row, a disabled row stays plain", async () => {
        const { rows } = await open(language, theme);
        const enabled = rows.find((row) => !row.hasAttribute("disabled") && !row.dataset.danger)!;
        const disabled = rows.find((row) => row.hasAttribute("disabled"))!;
        const plain = getComputedStyle(enabled).backgroundColor;
        await userEvent.hover(enabled);
        await settle();
        const lit = getComputedStyle(enabled).backgroundColor;
        expect(lit).not.toBe(plain);
        await userEvent.hover(disabled);
        await settle();
        expect(getComputedStyle(disabled).backgroundColor).toBe(plain);
        await userEvent.unhover(enabled);
        // Keyboard: close with Escape, reopen with the arrow key; the focused row
        // takes the same fill as under the pointer, a danger row its own tint.
        await userEvent.keyboard("{Escape}");
        await settle();
        await userEvent.keyboard("{ArrowDown}");
        await settle();
        const walk = rows.filter((row) => !row.hasAttribute("disabled"));
        expect(document.activeElement).toBe(walk[0]);
        expect(getComputedStyle(walk[0]!).backgroundColor).toBe(lit);
        const danger = rows.find((row) => row.dataset.danger !== undefined)!;
        for (let at = 0; at < walk.indexOf(danger); at++) await userEvent.keyboard("{ArrowDown}");
        await settle();
        expect(document.activeElement).toBe(danger);
        expect(getComputedStyle(danger).backgroundColor).not.toBe(plain);
        expect(getComputedStyle(danger).backgroundColor).not.toBe(lit);
      });
    });
  }
}

test("the menu stays inside a narrow panel", async () => {
  const { aside, menu } = await open("de", "light", 300);
  const panel = rect(aside);
  const box = rect(menu);
  expect(box.x).toBeGreaterThanOrEqual(panel.x);
  expect(box.x + box.width).toBeLessThanOrEqual(panel.x + panel.width);
});

test("the keyboard opens, walks and closes the menu and returns to the trigger", async () => {
  const { screen, trigger } = await open("en", "light");
  // Close it, then use only the keyboard.
  await userEvent.keyboard("{Escape}");
  await settle();
  expect(document.activeElement).toBe(trigger);
  await userEvent.keyboard("{ArrowDown}");
  await settle();
  const menu = screen.container.querySelector<HTMLElement>(".tool-more")!;
  const rows = [...menu.querySelectorAll<HTMLElement>(".ui-menu-item:not(:disabled)")];
  expect(document.activeElement).toBe(rows[0]);
  await userEvent.keyboard("{ArrowDown}");
  expect(document.activeElement).toBe(rows[1]);
  expect(menu.contains(document.activeElement)).toBe(true);
  await userEvent.keyboard("{Escape}");
  await settle();
  expect(document.activeElement).toBe(trigger);
  expect(menu.dataset.open).toBe("false");
});

test("Close tool / Close is a direct header button rather than inside the More menu", async () => {
  const check = async (props: Record<string, unknown>, expectedClose: string) => {
    const screen = await render(MenuHost, { labels: LABELS.en, ...props });
    const closeBtn = screen.container.querySelector<HTMLButtonElement>(
      `header button[aria-label="${expectedClose}"]`,
    );
    expect(closeBtn).not.toBeNull();
    await userEvent.click(screen.container.querySelector<HTMLButtonElement>(".tool-overflow")!);
    await settle();
    const labels = [...screen.container.querySelectorAll(".tool-more .ui-menu-item")].map((row) =>
      row.querySelector("span:not(.ui-menu-icon)")!.textContent!.trim(),
    );
    await cleanup();
    return labels;
  };
  expect(
    (await check({ tool: "notes" }, "Close tool")).filter((n) => n.startsWith("Close")),
  ).toEqual([]);
  expect(
    (await check({ tool: "ai", closeLabel: "Close" }, "Close")).filter((n) =>
      n.startsWith("Close"),
    ),
  ).toEqual([]);
});
