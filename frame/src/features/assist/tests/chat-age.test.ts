import { beforeEach, describe, expect, it, vi } from "vitest";
import * as m from "$shared/i18n/messages";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { chatAge } from "../lib/format";

// T-792: one compact age for both chat lists, with the full date and time as
// the tooltip, in the chosen date and time formats (DEC-072).

const state = vi.hoisted(() => ({ prefs: null as unknown as PreferenceFixture }));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  state.prefs = new PreferenceFixture();
  return { preferences: state.prefs };
});

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
// Saturday 12 December 2026, 14:05 local time.
const NOW = new Date(2026, 11, 12, 14, 5).getTime();
const before = (ms: number) => chatAge(NOW - ms, NOW).short;

beforeEach(() => {
  state.prefs.reset();
  state.prefs.values["ui.date-format"] = "dmy";
  state.prefs.values["ui.time-format"] = "24h";
});

describe("chat age", () => {
  it("reads now under a minute, and a time from a clock that went back as now", () => {
    expect(before(0)).toBe("now");
    expect(before(59 * SECOND)).toBe("now");
    expect(chatAge(NOW + HOUR, NOW).short).toBe("now");
  });

  it("counts whole minutes, hours, days and weeks with one unit letter", () => {
    expect(before(MINUTE)).toBe("1m");
    expect(before(15 * MINUTE + 30 * SECOND)).toBe("15m");
    expect(before(59 * MINUTE + 59 * SECOND)).toBe("59m");
    expect(before(HOUR)).toBe("1h");
    expect(before(8 * HOUR + 59 * MINUTE)).toBe("8h");
    expect(before(DAY - SECOND)).toBe("23h");
    expect(before(DAY)).toBe("1d");
    expect(before(2 * DAY + 3 * HOUR)).toBe("2d");
    expect(before(7 * DAY - SECOND)).toBe("6d");
    expect(before(7 * DAY)).toBe("1w");
    expect(before(3 * 7 * DAY + 6 * DAY)).toBe("3w");
  });

  it("writes the unit through the interface language's own messages", () => {
    expect(before(15 * MINUTE)).toBe(m.assist_age_minutes({ count: 15 }));
    expect(before(8 * HOUR)).toBe(m.assist_age_hours({ count: 8 }));
    expect(before(2 * DAY)).toBe(m.assist_age_days({ count: 2 }));
    expect(before(3 * 7 * DAY)).toBe(m.assist_age_weeks({ count: 3 }));
    expect(before(0)).toBe(m.assist_history_now());
  });

  it("gives a short date from four weeks on, in the chosen order, with the year only for another year", () => {
    expect(before(28 * DAY)).toBe("14.11.");
    state.prefs.values["ui.date-format"] = "mdy";
    expect(before(28 * DAY)).toBe("11/14");
    state.prefs.values["ui.date-format"] = "ymd";
    expect(before(28 * DAY)).toBe("11-14");
    state.prefs.values["ui.date-format"] = "dmy";
    const newYear = new Date(2027, 0, 10, 9, 0).getTime();
    expect(chatAge(new Date(2026, 11, 1, 9, 0).getTime(), newYear).short).toBe("01.12.2026");
  });

  it("puts the full date and time in the tooltip and the exact time in iso", () => {
    const then = new Date(2026, 11, 12, 9, 7).getTime();
    const age = chatAge(then, NOW);
    expect(age.short).toBe("4h");
    expect(age.full).toBe("12.12.2026 09:07");
    expect(new Date(age.iso).getTime()).toBe(then);
    state.prefs.values["ui.time-format"] = "12h";
    expect(chatAge(then, NOW).full).toContain("09:07");
    expect(chatAge(then, NOW).full).not.toContain("21");
  });

  it("answers empty strings for a missing time or one that is not a date", () => {
    for (const then of [null, undefined, Number.NaN, Number.POSITIVE_INFINITY, 9e15])
      expect(chatAge(then, NOW)).toEqual({ short: "", full: "", iso: "" });
    expect(chatAge(NOW, Number.NaN)).toEqual({ short: "", full: "", iso: "" });
  });
});
