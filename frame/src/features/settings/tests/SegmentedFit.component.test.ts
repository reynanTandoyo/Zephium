import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { WorkDecisionPreferenceV1 } from "$shared/ipc/bindings";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import SegmentedControl from "$shared/ui/SegmentedControl";
import WorkDecisions from "../components/WorkDecisions.svelte";

const native = vi.hoisted(() => ({ read: vi.fn(), set: vi.fn(), key: vi.fn(), clear: vi.fn() }));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    workDecisionPreference: native.read,
    workSetDecisionPreference: native.set,
    workSetDecisionKey: native.key,
    workClearDecisionKey: native.clear,
  });
});

const PROFILE = "00000000000000000000000001";
const preference = (
  choice: WorkDecisionPreferenceV1["choice"],
  key = true,
): WorkDecisionPreferenceV1 => ({
  version: 1,
  profile: PROFILE,
  choice,
  effective: choice === "recommended" && !key ? "standard" : choice,
  typesafe_key_present: key,
  error: null,
});

const rect = (el: Element) => {
  const r = el.getBoundingClientRect();
  return {
    x: Math.round(r.x),
    y: Math.round(r.y),
    width: Math.round(r.width),
    height: Math.round(r.height),
  };
};

afterEach(async () => {
  document.documentElement.removeAttribute("data-font-size");
  document.documentElement.removeAttribute("data-theme");
  await applyLanguage("en");
  native.read.mockReset();
  native.set.mockReset();
});

test("WorkDecisions fits its labels in en, de and ru at sizes 12 and 18 without shifting the row", async () => {
  await page.viewport(1200, 800);
  const locales = ["en", "de", "ru"] as const;
  const sizes = ["12", "18"] as const;
  const themes = ["dark", "light"] as const;

  for (const theme of themes) {
    document.documentElement.dataset.theme = theme;
    for (const locale of locales) {
      await applyLanguage(locale);
      for (const size of sizes) {
        document.documentElement.dataset.fontSize = size;
        native.read.mockResolvedValue(preference("recommended", true));
        native.set.mockResolvedValue(preference("standard", true));

        const screen = await render(WorkDecisions, { profile: PROFILE });
        const row = screen.container.querySelector<HTMLElement>('[data-setting="work.decisions"]')!;
        const before = rect(row);

        const segmented = row.querySelector<HTMLElement>(".segmented");
        if (segmented) {
          const rowBox = row.getBoundingClientRect();
          const ctrlBox = segmented.getBoundingClientRect();
          expect(ctrlBox.left, `${theme}/${locale}/${size} left`).toBeGreaterThanOrEqual(
            rowBox.left - 1,
          );
          expect(ctrlBox.right, `${theme}/${locale}/${size} right`).toBeLessThanOrEqual(
            rowBox.right + 1,
          );
          const texts = segmented.querySelectorAll<HTMLElement>(".text");
          expect(texts.length).toBe(3);
          for (const text of texts) {
            expect(
              text.scrollWidth,
              `${theme}/${locale}/${size} "${text.textContent}"`,
            ).toBeLessThanOrEqual(text.clientWidth + 1);
          }
          await screen.getByRole("radio", { name: m.settings_decisions_standard() }).click();
        } else {
          const trigger = row.querySelector<HTMLElement>('[role="combobox"], button')!;
          expect(
            trigger.scrollWidth,
            `${theme}/${locale}/${size} select trigger`,
          ).toBeLessThanOrEqual(trigger.clientWidth + 1);
        }

        const after = rect(row);
        expect(after, `${theme}/${locale}/${size} stable row`).toEqual(before);
        await screen.unmount();
      }
    }
  }
});

test("WorkDecisions choice is operable with keyboard and keeps focus", async () => {
  await page.viewport(1200, 800);
  document.documentElement.dataset.theme = "dark";
  document.documentElement.dataset.fontSize = "14";
  native.read.mockResolvedValue(preference("recommended", true));
  native.set.mockResolvedValue(preference("standard", true));

  const screen = await render(WorkDecisions, { profile: PROFILE });
  const row = screen.container.querySelector<HTMLElement>('[data-setting="work.decisions"]')!;
  const before = rect(row);

  await expect.element(screen.getByRole("radio", { name: "Recommended" })).toBeChecked();
  await userEvent.tab();
  const active = document.activeElement as HTMLElement | null;
  expect(active && row.contains(active)).toBe(true);

  await userEvent.keyboard("{ArrowRight}");
  expect(native.set).toHaveBeenCalledWith(PROFILE, "standard");
  await expect.element(screen.getByRole("radio", { name: "Standard" })).toBeChecked();
  expect(document.activeElement).toBe(
    row.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]'),
  );
  expect(rect(row)).toEqual(before);
});

test("other Settings SegmentedControl usages fit their labels in en, de and ru at sizes 12 and 18", async () => {
  await page.viewport(1200, 800);
  const locales = ["en", "de", "ru"] as const;
  const sizes = ["12", "18"] as const;

  for (const locale of locales) {
    await applyLanguage(locale);
    for (const size of sizes) {
      document.documentElement.dataset.fontSize = size;

      // AppearancePage size picker
      const appearance = await render(SegmentedControl, {
        label: m.look_size(),
        size: "compact",
        value: size,
        options: ["12", "13", "14", "15", "16", "17", "18"].map((v) => ({ value: v, label: v })),
      });
      for (const text of appearance.container.querySelectorAll<HTMLElement>(".text")) {
        expect(text.scrollWidth, `appearance ${locale}/${size}`).toBeLessThanOrEqual(
          text.clientWidth + 1,
        );
      }
      await appearance.unmount();

      // SitesPage compact access picker
      const sites = await render(SegmentedControl, {
        label: m.settings_sites_access({ name: "example.com" }),
        size: "compact",
        value: "ask",
        options: [
          { value: "always", label: m.settings_sites_always() },
          { value: "ask", label: m.settings_sites_ask() },
          { value: "never", label: m.settings_sites_never() },
        ],
      });
      for (const text of sites.container.querySelectorAll<HTMLElement>(".text")) {
        expect(
          text.scrollWidth,
          `sites ${locale}/${size} "${text.textContent}"`,
        ).toBeLessThanOrEqual(text.clientWidth + 1);
      }
      await sites.unmount();
    }
  }
});
