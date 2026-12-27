import { expect } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { fonts, theme } from "$domain/appearance";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { audit, worse, type Audit } from "$shared/testing/scale-audit";
import * as settings from "../lib/settings-state.svelte";
import { sections } from "../lib/settings-model";
import SettingsLookStage from "./SettingsLookStage.svelte";

// Every interface size from 12 to 18 against the default (13): no Settings
// page may clip, overlap or spill anything the default does not, in English,
// Russian, German read right to left, and in the widest bundled face. Real
// Chromium rectangles; see `shared/testing/scale-audit.ts` for what counts.
// Each language has a test file of its own, so they run side by side.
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

/** Puts language and direction back; for `afterEach`. */
export async function resetLook() {
  document.documentElement.dir = "ltr";
  await applyLanguage("en");
}

/** Every Settings page in one language and font, at each of `sizes`, against the default size. */
export async function holdsAtEverySize(
  locale: string,
  font: string,
  rtl: boolean,
  sizes: readonly string[],
) {
  const report: Record<string, Audit> = {};
  for (const size of ["13", ...sizes.filter((entry) => entry !== "13")]) {
    await page.viewport(1100, 800);
    await look(font, size, locale, rtl);
    const tag = `${locale}${rtl ? "-rtl" : ""}/${font}/${size}`;
    const stage = await render(SettingsLookStage);
    await settle();
    for (const section of sections) {
      settings.select(section.id);
      await settle(160);
      report[`settings:${section.id} ${tag}`] = audit(document.body);
    }
    await stage.unmount();
  }
  const broken: string[] = [];
  for (const [key, value] of Object.entries(report)) {
    if (key.endsWith("/13")) continue;
    const fresh = worse(report[key.slice(0, key.lastIndexOf("/")) + "/13"]!, value);
    if (fresh.length) broken.push(`${key}\n   ${fresh.slice(0, 6).join("\n   ")}`);
  }
  expect(broken).toEqual([]);
}
