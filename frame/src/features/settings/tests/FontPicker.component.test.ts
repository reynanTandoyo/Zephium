import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { fonts, theme } from "$domain/appearance";
import { preferences } from "$domain/preferences";
import { applyLanguage } from "$shared/lib/locale.svelte";
import AppearanceStage from "./AppearanceStage.svelte";

const native = vi.hoisted(() => ({ settings: {} as Record<string, string> }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async (key: string, value: string) => {
      native.settings[key] = value;
      return { accepted: true, operation_id: null };
    },
  });
});

const settle = (ms = 200) => new Promise((done) => setTimeout(done, ms));
const files = () =>
  performance
    .getEntriesByType("resource")
    .map((entry) => entry.name)
    .filter((name) => /\.woff2(?:$|\?)/u.test(name))
    .map((name) => /([^/]+\.woff2)/u.exec(name)![1]!);

afterEach(async () => {
  preferences.dispose();
  document.documentElement.dir = "ltr";
  await applyLanguage("en");
});

function customization(font: string, fontSize = "13") {
  return {
    theme: "zephium",
    custom: "",
    level: "50",
    contrast: false,
    font,
    fontSize,
    codeFont: "system",
  };
}

test("a font file is requested only after its font is chosen", async () => {
  performance.clearResourceTimings();
  // The system face, and an interface size, need no file at all.
  theme.applyCustomization(customization("system", "16"));
  await settle();
  expect(document.documentElement.dataset.fontSize).toBe("16");
  expect(document.documentElement.dataset.font).toBe("system");
  expect(files()).toEqual([]);

  // Choosing Lexend fetches Lexend's Latin file and no other font's.
  theme.applyCustomization(customization("lexend"));
  await expect.poll(() => document.documentElement.dataset.font).toBe("lexend");
  await settle();
  expect(files().length).toBeGreaterThan(0);
  expect(files().every((name) => name.startsWith("lexend-"))).toBe(true);
});

test("the face shows once it has arrived, never before", async () => {
  expect(fonts.isFontReady("nunito")).toBe(false);
  theme.applyCustomization(customization("nunito"));
  // The previous face stays until the file is there.
  expect(document.documentElement.dataset.font).not.toBe("nunito");
  await expect.poll(() => document.documentElement.dataset.font).toBe("nunito");
  expect(fonts.isFontReady("nunito")).toBe(true);
  expect(document.fonts.check('500 13px "Zephium Nunito"', "Aa")).toBe(true);
});

test("a font an earlier release stored is shown as the face it became", async () => {
  theme.applyCustomization(customization("serif"));
  await expect.poll(() => document.documentElement.dataset.font).toBe("source-serif");
  theme.applyCustomization(customization("mystery", "99"));
  await expect.poll(() => document.documentElement.dataset.font).toBe("system");
  expect(document.documentElement.dataset.fontSize).toBe("13");
});

test("the picker keeps one grid of nine tiles at every size, in every language", async () => {
  await page.viewport(1100, 900);
  native.settings = { appearance: "dark", "ui.font": "serif" };
  document.documentElement.dataset.theme = "dark";
  await preferences.init();
  const screen = await render(AppearanceStage);
  await settle(500);
  const radios = () => [
    ...document.querySelectorAll<HTMLElement>('[role="radiogroup"][aria-label] .face'),
  ];
  expect(radios()).toHaveLength(9);
  // The stored "serif" is checked as Source Serif 4.
  expect(
    radios()
      .filter((tile) => tile.getAttribute("aria-checked") === "true")
      .map((tile) => tile.dataset.face),
  ).toEqual(["source-serif"]);

  // Measured inside the grid: what is above it grows with the text size.
  const shape = () => {
    const grid = document.querySelector<HTMLElement>(".faces")!;
    const origin = grid.getBoundingClientRect();
    return radios().map((tile) => {
      const rect = tile.getBoundingClientRect();
      return [rect.x - origin.x, rect.y - origin.y, rect.width, rect.height].map(
        (n) => Math.round(n * 10) / 10,
      );
    });
  };
  const base = shape();
  // Three columns of equal tiles, 74px tall.
  expect(new Set(base.map(([, y]) => y)).size).toBe(3);
  expect(new Set(base.map(([, , , height]) => height))).toEqual(new Set([74]));
  expect(new Set(base.map(([, , width]) => width)).size).toBe(1);

  for (const [locale, rtl] of [
    ["en", false],
    ["de", false],
    ["ru", false],
    ["de", true],
  ] as const) {
    await applyLanguage(locale);
    document.documentElement.dir = rtl ? "rtl" : "ltr";
    for (const size of fonts.FONT_SIZES) {
      theme.applyCustomization(customization("serif", size));
      await settle(60);
      const now = shape();
      // Rows (y, width, height) never move; in RTL only the columns mirror.
      expect(
        now.map(([, y, width, height]) => [y, width, height]),
        `${locale}${rtl ? " rtl" : ""} ${size}`,
      ).toEqual(base.map(([, y, width, height]) => [y, width, height]));
    }
  }
  await screen.unmount();
});

test("choosing a face writes its id once and the size control offers 12 to 18", async () => {
  await page.viewport(1100, 900);
  native.settings = { appearance: "dark" };
  document.documentElement.dataset.theme = "dark";
  await preferences.init();
  const screen = await render(AppearanceStage);
  await settle(400);
  await screen.getByRole("radio", { name: "Inter" }).click();
  await expect.poll(() => native.settings["ui.font"]).toBe("inter");
  const sizes = document.querySelector<HTMLElement>('[data-setting="appearance.font-size"]')!;
  expect(
    [...sizes.querySelectorAll('[role="radio"]')].map((node) => node.textContent?.trim()),
  ).toEqual(["12", "13", "14", "15", "16", "17", "18"]);
  await screen.getByRole("radio", { name: "18", exact: true }).click();
  await expect.poll(() => native.settings["ui.font-size"]).toBe("18");
  await screen.unmount();
});
