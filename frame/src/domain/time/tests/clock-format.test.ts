import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import {
  firstWeekday,
  formatClock,
  formatHour,
  formatZoneHour,
  timeFormat,
  timeOptions,
  zoneShortName,
} from "../clock-format";
import { firstDayOfWeek } from "../time-model";

const state = vi.hoisted(() => ({
  prefs: null as unknown as PreferenceFixture,
  locale: "en",
}));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  state.prefs = new PreferenceFixture();
  return { preferences: state.prefs };
});

vi.mock("$shared/i18n/runtime", () => ({ getLocale: () => state.locale }));

// 16:05 on a Wednesday.
const afternoon = new Date(2026, 5, 10, 16, 5);

beforeEach(() => {
  state.prefs.reset();
  state.locale = "en";
});

describe("time format", () => {
  it("reads the setting and treats anything unknown as system", () => {
    expect(timeFormat()).toBe("system");
    state.prefs.values["ui.time-format"] = "12h";
    expect(timeFormat()).toBe("12h");
    state.prefs.values["ui.time-format"] = "24h";
    expect(timeFormat()).toBe("24h");
    state.prefs.values["ui.time-format"] = "13h";
    expect(timeFormat()).toBe("system");
  });

  it("gives the Intl options for each format", () => {
    expect(timeOptions("12h")).toEqual({ hour12: true });
    expect(timeOptions("24h")).toEqual({ hourCycle: "h23" });
    expect(timeOptions("system")).toEqual({});
  });

  it("writes a time of day in 12 and 24 hour, whatever the language", () => {
    for (const locale of ["en", "de", "ru"]) {
      state.locale = locale;
      state.prefs.values["ui.time-format"] = "24h";
      expect(formatClock(afternoon)).toBe("16:05");
      state.prefs.values["ui.time-format"] = "12h";
      const twelve = formatClock(afternoon);
      expect(twelve).toContain("04:05");
      expect(twelve).not.toContain("16");
    }
  });

  it("follows the language when set to system", () => {
    expect(formatClock(afternoon)).toMatch(/^04:05\sPM$/u);
    state.locale = "de";
    expect(formatClock(afternoon)).toBe("16:05");
    state.locale = "ru";
    expect(formatClock(afternoon)).toBe("16:05");
    state.prefs.values["ui.time-format"] = "nonsense";
    expect(formatClock(afternoon)).toBe("16:05");
  });

  it("adds extra fields without losing the format", () => {
    state.prefs.values["ui.time-format"] = "24h";
    const text = formatClock(afternoon, { weekday: "long" });
    expect(text).toContain("Wednesday");
    expect(text).toContain("16:05");
  });

  it("labels grid hours", () => {
    state.prefs.values["ui.time-format"] = "12h";
    expect(formatHour(4)).toMatch(/^4\sAM$/u);
    expect(formatHour(16)).toMatch(/^4\sPM$/u);
    state.prefs.values["ui.time-format"] = "24h";
    expect(formatHour(4)).toBe("04:00");
    expect(formatHour(0)).toBe("00:00");
    state.prefs.values["ui.time-format"] = "system";
    expect(formatHour(4)).toMatch(/^4\sAM$/u);
    state.locale = "de";
    expect(formatHour(4)).toBe("04 Uhr");
    state.locale = "ru";
    state.prefs.values["ui.time-format"] = "24h";
    expect(formatHour(16)).toBe("16:00");
  });
});

describe("a second time zone (T-722)", () => {
  // 15:00 UTC on 13 January 2026.
  const at = new Date(Date.UTC(2026, 0, 13, 15));

  it("labels the same instant in another zone, with minutes only when off by part of an hour", () => {
    state.prefs.values["ui.time-format"] = "24h";
    expect(formatZoneHour(at, "America/New_York")).toBe("10:00");
    expect(formatZoneHour(at, "Asia/Kolkata")).toBe("20:30");
    state.prefs.values["ui.time-format"] = "12h";
    expect(formatZoneHour(at, "America/New_York")).toMatch(/^10\sAM$/u);
    expect(formatZoneHour(at, "Asia/Kolkata")).toMatch(/^8:30\sPM$/u);
  });

  it("gives an unknown zone no label and its own id as a name", () => {
    expect(formatZoneHour(at, "Mars/Olympus")).toBe("");
    expect(zoneShortName("Mars/Olympus", at)).toBe("Mars/Olympus");
    expect(zoneShortName("America/New_York", at)).toBe("EST");
  });
});

describe("first day of the week", () => {
  it("follows the chosen day, counted from Sunday as 0", () => {
    state.prefs.values["ui.week-start"] = "sunday";
    expect(firstWeekday()).toBe(0);
    state.prefs.values["ui.week-start"] = "monday";
    expect(firstWeekday()).toBe(1);
    state.prefs.values["ui.week-start"] = "saturday";
    expect(firstWeekday()).toBe(6);
  });

  it("uses the locale's first day for system and for unknown values", () => {
    const locale = firstDayOfWeek() % 7;
    expect(firstWeekday()).toBe(locale);
    state.prefs.values["ui.week-start"] = "system";
    expect(firstWeekday()).toBe(locale);
    state.prefs.values["ui.week-start"] = "friday";
    expect(firstWeekday()).toBe(locale);
  });
});
