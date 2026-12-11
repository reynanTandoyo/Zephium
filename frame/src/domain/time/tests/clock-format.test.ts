import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import {
  dateFormat,
  dateLocale,
  datePattern,
  firstWeekday,
  formatClock,
  formatDate,
  formatDateTime,
  formatDayKey,
  formatDayMonth,
  formatTimeValue,
  parseDateText,
  parseTimeValue,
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

describe("date format (T-738)", () => {
  const day = new Date(2026, 11, 9, 21, 36, 31);

  it("reads the setting and treats anything unknown as system", () => {
    expect(dateFormat()).toBe("system");
    for (const value of ["dmy", "mdy", "ymd"] as const) {
      state.prefs.values["ui.date-format"] = value;
      expect(dateFormat()).toBe(value);
    }
    state.prefs.values["ui.date-format"] = "dd.mm.yyyy";
    expect(dateFormat()).toBe("system");
  });

  it("writes a date in numbers in each format", () => {
    expect(formatDate(day, "dmy")).toBe("09.12.2026");
    expect(formatDate(day, "mdy")).toBe("12/09/2026");
    expect(formatDate(day, "ymd")).toBe("2026-12-09");
    expect(formatDayMonth(day, "dmy")).toBe("09.12.");
    expect(formatDayMonth(day, "mdy")).toBe("12/09");
    expect(formatDayKey("2026-12-09", "dmy")).toBe("09.12.2026");
    expect(formatDayKey("", "dmy")).toBe("");
    expect(formatDayKey("9.12.2026", "dmy")).toBe("");
  });

  it("writes a date and time in the chosen formats, not the locale's", () => {
    state.prefs.values["ui.date-format"] = "dmy";
    state.prefs.values["ui.time-format"] = "24h";
    expect(formatDateTime(day)).toBe("09.12.2026 21:36");
  });

  it("puts the day first for English words when the date format does", () => {
    expect(dateLocale("dmy")).toBe("en-GB");
    expect(dateLocale("mdy")).toBe("en-US");
    state.locale = "de";
    expect(dateLocale("dmy")).toBe("de");
  });

  it("names the pattern an empty field shows", () => {
    expect(datePattern("dmy")).toBe("DD.MM.YYYY");
    expect(datePattern("mdy")).toBe("MM/DD/YYYY");
    expect(datePattern("ymd")).toBe("YYYY-MM-DD");
    state.locale = "de";
    expect(datePattern("system")).toBe("DD/MM/YYYY");
  });

  it("reads a typed date in the chosen order, with any separator", () => {
    expect(parseDateText("09.12.2026", "dmy")).toBe("2026-12-09");
    expect(parseDateText("9/12/26", "dmy")).toBe("2026-12-09");
    expect(parseDateText("12/09/2026", "mdy")).toBe("2026-12-09");
    expect(parseDateText("2026-12-09", "dmy")).toBe("2026-12-09");
    expect(parseDateText("2026-12-09", "mdy")).toBe("2026-12-09");
  });

  it("refuses what is not a real day", () => {
    for (const text of [
      "",
      "31.02.2026",
      "13.13.2026",
      "1.2",
      "1.2.3.4",
      "aa.bb.cccc",
      "1.1.12345",
    ]) {
      expect(parseDateText(text, "dmy"), text).toBeNull();
    }
  });

  it("writes and reads a time of day", () => {
    expect(formatTimeValue("21:05", "24h")).toBe("21:05");
    expect(formatTimeValue("21:05", "12h")).toMatch(/^09:05\sPM$/u);
    expect(formatTimeValue("", "24h")).toBe("");
    expect(parseTimeValue("9")).toBe("09:00");
    expect(parseTimeValue("930")).toBe("09:30");
    expect(parseTimeValue("21:30")).toBe("21:30");
    expect(parseTimeValue("9.30")).toBe("09:30");
    expect(parseTimeValue("9:30 pm")).toBe("21:30");
    expect(parseTimeValue("12:15 AM")).toBe("00:15");
    expect(parseTimeValue("12 pm")).toBe("12:00");
    for (const text of ["", "24:00", "9:60", "13 pm", "nine", "9:3"]) {
      expect(parseTimeValue(text), text).toBeNull();
    }
  });
});
