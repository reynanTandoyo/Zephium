import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import { tick } from "svelte";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import * as m from "$shared/i18n/messages";
import PerformancePage from "../components/sections/PerformancePage.svelte";

// T-800: Resource preference describes the picked choice, not one summary.
const native = vi.hoisted(() => ({ prefs: null as unknown as PreferenceFixture }));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.prefs = new PreferenceFixture();
  return { preferences: native.prefs };
});

const CHOICES = [
  {
    value: "balanced",
    label: m.pref_performance_memory_option_0,
    text: m.pref_performance_memory_option_0_help,
  },
  {
    value: "save-memory",
    label: m.pref_performance_memory_option_1,
    text: m.pref_performance_memory_option_1_help,
  },
  {
    value: "keep-ready",
    label: m.pref_performance_memory_option_2,
    text: m.pref_performance_memory_option_2_help,
  },
] as const;

beforeEach(() => {
  native.prefs.reset();
  native.prefs.values = {
    "performance.sleep": "true",
    "performance.after": "15",
    "performance.memory": "balanced",
    "performance.exceptions": "",
  };
});

afterEach(async () => {
  await applyLanguage("en");
  await page.viewport(1280, 800);
});

const row = (container: HTMLElement) =>
  container.querySelector<HTMLElement>('[data-setting="performance.memory"]')!;
const trigger = (container: HTMLElement) =>
  row(container).querySelector<HTMLElement>(".ui-select")!;
const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return { x, y, width, height };
};
/** The texts a sighted person sees in the row's description. */
const visibleDetails = (container: HTMLElement) =>
  [...row(container).querySelectorAll<HTMLElement>("[data-choice]")]
    .filter((element) => getComputedStyle(element).visibility === "visible")
    .map((element) => element.textContent);
const describedBy = (container: HTMLElement) =>
  document.getElementById(trigger(container).getAttribute("aria-describedby") ?? "")?.textContent;

test("each choice picked in the menu shows its own description and is read with the control", async () => {
  const screen = await render(PerformancePage);
  for (const choice of [CHOICES[1], CHOICES[2], CHOICES[0]]) {
    await screen.getByRole("button", { name: m.pref_performance_memory() }).click();
    await page.getByRole("option", { name: choice.label() }).click();
    await expect.poll(() => native.prefs.values["performance.memory"]).toBe(choice.value);
    await expect.poll(() => visibleDetails(screen.container)).toEqual([choice.text()]);
    await expect
      .element(screen.getByRole("button", { name: m.pref_performance_memory() }))
      .toHaveAccessibleDescription(choice.text());
    expect(describedBy(screen.container)).toBe(choice.text());
    // The other choices' texts only hold the height; they are not read out.
    for (const other of CHOICES.filter((entry) => entry !== choice)) {
      const element = row(screen.container).querySelector(`[data-choice="${other.value}"]`)!;
      expect(element.getAttribute("aria-hidden")).toBe("true");
      expect(getComputedStyle(element).visibility).toBe("hidden");
    }
  }
  // The one summary is no longer shown in the row; search still uses it.
  expect(row(screen.container).textContent).not.toContain(m.pref_performance_memory_help());
});

test("a value native does not know shows the default choice's description", async () => {
  native.prefs.values["performance.memory"] = "turbo";
  const screen = await render(PerformancePage);
  await expect.poll(() => visibleDetails(screen.container)).toEqual([CHOICES[0].text()]);
  expect(describedBy(screen.container)).toBe(CHOICES[0].text());
});

test("a select without per-choice texts keeps its one description and no reference", async () => {
  const screen = await render(PerformancePage);
  const after = screen.container.querySelector<HTMLElement>('[data-setting="performance.after"]')!;
  expect(after.querySelector("[data-choice]")).toBeNull();
  expect(after.querySelector(".ui-select")!.hasAttribute("aria-describedby")).toBe(false);
});

for (const language of ["en", "de", "ru"] as const) {
  describe(language, () => {
    for (const width of [1280, 560]) {
      test(`at ${width}px switching the choice keeps the row and the page still (DEC-022)`, async () => {
        await page.viewport(width, 800);
        await applyLanguage(language);
        const screen = await render(PerformancePage);
        await tick();
        const exceptions = screen.getByLabelText("URL").element();
        const measure = () => ({
          row: rect(row(screen.container)),
          control: rect(trigger(screen.container)),
          next: rect(exceptions),
        });
        const before = measure();
        const tallest = Math.max(
          ...[...row(screen.container).querySelectorAll("[data-choice]")].map(
            (element) => element.getBoundingClientRect().height,
          ),
        );
        for (const choice of [CHOICES[1], CHOICES[2], CHOICES[0]]) {
          native.prefs.values["performance.memory"] = choice.value;
          await tick();
          await expect.poll(() => visibleDetails(screen.container)).toEqual([choice.text()]);
          expect(describedBy(screen.container)).toBe(choice.text());
          expect(measure()).toEqual(before);
          // The reserved space is the longest text in this language and width.
          const detail = row(screen.container).querySelector(".choice-detail")!;
          expect(detail.getBoundingClientRect().height).toBeCloseTo(tallest, 0);
        }
      });
    }
  });
}
