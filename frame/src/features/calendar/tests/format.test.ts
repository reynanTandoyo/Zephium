import { expect, test } from "vitest";
import { viewTitle, viewTitles } from "../lib/format";

// T-761: the toolbar picks the longest of a title's forms that fits.
const week = Array.from({ length: 7 }, (_, index) => new Date(2026, 11, 7 + index));

test("a span of days comes with and without its year, full form first", () => {
  const forms = viewTitles("week", week, week[0]!);
  expect(forms).toHaveLength(2);
  expect(forms[0]).toMatch(/2026/u);
  expect(forms[1]).not.toMatch(/2026/u);
  expect(forms[1]).toMatch(/7.*13/u);
  expect(viewTitle("week", week, week[0]!)).toBe(forms[0]);
});

test("each shorter form is no longer than the one before", () => {
  const day = [new Date(2026, 11, 9)];
  for (const [view, days] of [
    ["week", week],
    ["days", week.slice(0, 3)],
    ["day", day],
    ["month", day],
    ["agenda", week],
  ] as const) {
    const forms = viewTitles(view, days, days[0]!);
    expect(forms.length).toBeGreaterThan(0);
    for (let index = 1; index < forms.length; index++)
      expect(forms[index]!.length).toBeLessThanOrEqual(forms[index - 1]!.length);
    // No form is cut: none ends in an ellipsis.
    for (const form of forms) expect(form).not.toMatch(/…$/u);
  }
});

test("a year has a single form and repeated forms are dropped", () => {
  expect(viewTitles("year", [], new Date(2026, 5, 1))).toEqual(["2026"]);
  const forms = viewTitles("month", [], new Date(2026, 4, 1));
  expect(new Set(forms).size).toBe(forms.length);
});

test("a span across the turn of the year still names both ends", () => {
  const turn = Array.from({ length: 7 }, (_, index) => new Date(2026, 11, 28 + index));
  const [full, short] = viewTitles("week", turn, turn[0]!);
  expect(full).toMatch(/2026.*2027/u);
  expect(short).toMatch(/28.*3/u);
});
