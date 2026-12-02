import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import { fonts, theme } from "$domain/appearance";
import { preferences } from "$domain/preferences";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import { audit, worse, type Audit } from "$shared/testing/scale-audit";
import MailPage from "../components/MailPage.svelte";

// Mail at every interface size from 12 to 18: the list, the reading pane and
// the compose window clip, overlap and spill nothing the default size does not.
const native = vi.hoisted(() => ({ settings: {} as Record<string, string> }));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  const { account, folders, message, ok, pageOf } = await import("./fixtures");
  const messages = [1, 2, 3, 4].map((uid) => message(uid));
  return mockBindings({
    mailAccounts: async () => ok([account]),
    mailFolders: async () => ok(folders),
    mailMessages: async () => pageOf(messages),
    mailWatch: async () => ok(null),
    mailSearch: async () => pageOf(messages),
    mailContacts: async () => ok([]),
    mailRules: async () => ok([]),
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async (key: string, value: string) => {
      native.settings[key] = value;
      return { accepted: true, operation_id: null };
    },
  } as never);
});

const settle = (ms = 150) => new Promise((done) => setTimeout(done, ms));

afterEach(async () => {
  document.documentElement.dir = "ltr";
  await applyLanguage("en");
  preferences.dispose();
});

async function look(font: string, size: string, locale: string, rtl: boolean) {
  // As the shell does: the stored size drives both the tokens and the list's
  // row height, which is computed from it.
  native.settings = { "ui.font": font, "ui.font-size": size };
  preferences.dispose();
  await preferences.init();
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

const combos: [locale: string, font: string, rtl: boolean, sizes: readonly string[]][] = [
  ["en", "system", false, fonts.FONT_SIZES],
  ["ru", "system", false, fonts.FONT_SIZES],
  ["de", "system", true, fonts.FONT_SIZES],
  ["de", "lexend", false, ["12", "18"]],
];

test("Mail holds at every interface size", async () => {
  const report: Record<string, Audit> = {};
  for (const [locale, font, rtl, sizes] of combos) {
    for (const size of ["13", ...sizes.filter((entry) => entry !== "13")]) {
      await page.viewport(1100, 800);
      await look(font, size, locale, rtl);
      const tag = `${locale}${rtl ? "-rtl" : ""}/${font}/${size}`;
      const screen = await render(MailPage);
      screen.container.style.cssText = "inline-size:1080px;block-size:780px";
      await settle(400);
      report[`mail ${tag}`] = audit(screen.container);
      // Every line of a conversation row keeps room for its text.
      const row = document.querySelector<HTMLElement>(".row");
      expect(row, tag).not.toBeNull();
      // (the snippet line is set at the label size, the others at the body size)
      for (const line of row!.querySelectorAll<HTMLElement>(":scope > :not(.rail)")) {
        const text = line.querySelector<HTMLElement>(".snippet") ?? line;
        const px = parseFloat(getComputedStyle(text).fontSize);
        expect(line.getBoundingClientRect().height, `${tag} ${line.className}`).toBeGreaterThan(
          px * 1.2,
        );
      }
      [...document.querySelectorAll<HTMLElement>("button")]
        .find((button) => (button.getAttribute("aria-label") ?? "").includes(m.mail_action_new()))
        ?.click();
      await settle(300);
      report[`mail-compose ${tag}`] = audit(document.body);
      await screen.unmount();
    }
  }
  const broken: string[] = [];
  for (const [key, value] of Object.entries(report)) {
    if (key.endsWith("/13")) continue;
    const fresh = worse(report[key.slice(0, key.lastIndexOf("/")) + "/13"]!, value);
    if (fresh.length) broken.push(`${key}\n   ${fresh.slice(0, 6).join("\n   ")}`);
  }
  expect(broken).toEqual([]);
}, 900000);
