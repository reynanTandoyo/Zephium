import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { fonts, theme } from "$domain/appearance";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { audit, heights, worse, type Audit } from "$shared/testing/scale-audit";
import SidebarLook from "./SidebarLook.svelte";

// The sidebar at every interface size from 12 to 18: its rows keep their
// height and nothing clips, overlaps or spills that the default size does not.
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    runCommand: vi.fn(async () => ({ accepted: true, operation_id: null })),
    sidebarSetHidden: async () => {},
    sidebarPeek: async () => {},
    sidebarSetWidth: vi.fn(async () => undefined),
    sidebarResize: async () => false,
    sidebarResizeGuide: async () => true,
  });
});

const settle = (ms = 120) => new Promise((done) => setTimeout(done, ms));

async function look(font: string, size: string, locale: string, rtl: boolean) {
  await applyLanguage(locale);
  document.documentElement.dir = rtl ? "rtl" : "ltr";
  await fonts.loadFont(fonts.canonicalFont(font));
  theme.applyCustomization({
    theme: "zephium",
    custom: "",
    level: "50",
    contrast: false,
    font,
    fontSize: size,
    codeFont: "system",
  });
  await settle(60);
}

afterEach(async () => {
  document.documentElement.dir = "ltr";
  await applyLanguage("en");
});

const combos: [locale: string, font: string, rtl: boolean, sizes: readonly string[]][] = [
  ["en", "system", false, fonts.FONT_SIZES],
  ["ru", "system", false, fonts.FONT_SIZES],
  ["de", "system", true, fonts.FONT_SIZES],
  ["en", "lexend", false, ["12", "18"]],
];

test("the sidebar keeps its rows and clips nothing at every interface size", async () => {
  const report: Record<string, Audit> = {};
  const rows: Record<string, number[]> = {};
  for (const [locale, font, rtl, sizes] of combos) {
    for (const compact of [false, true]) {
      for (const size of ["13", ...sizes.filter((entry) => entry !== "13")]) {
        await page.viewport(1100, 800);
        await look(font, size, locale, rtl);
        const tag = `${compact ? "rail" : "column"} ${locale}${rtl ? "-rtl" : ""}/${font}/${size}`;
        const side = await render(SidebarLook, { props: { compact } });
        await settle();
        report[tag] = audit(side.container);
        rows[tag] = heights(side.container, ".browse-tab, .mode, .dock-row > *");
        await side.unmount();
      }
    }
  }
  const broken: string[] = [];
  for (const [key, value] of Object.entries(report)) {
    if (key.endsWith("/13")) continue;
    const fresh = worse(report[key.slice(0, key.lastIndexOf("/")) + "/13"]!, value);
    if (fresh.length) broken.push(`${key}\n   ${fresh.slice(0, 6).join("\n   ")}`);
    // Rows and tiles are the same height at every size.
    expect(rows[key], key).toEqual(rows[key.slice(0, key.lastIndexOf("/")) + "/13"]);
  }
  expect(broken).toEqual([]);
}, 600000);
