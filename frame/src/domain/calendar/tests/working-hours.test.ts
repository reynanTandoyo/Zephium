import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { isWorkingDay, workingMinutes } from "../working-hours";

const state = vi.hoisted(() => ({
  prefs: null as unknown as PreferenceFixture,
}));

vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  state.prefs = new PreferenceFixture();
  return { preferences: state.prefs };
});

// June 2026: the 8th is a Monday, so 13 is a Saturday and 14 a Sunday.
const monday = new Date(2026, 5, 8, 12);
const tuesday = new Date(2026, 5, 9, 12);
const friday = new Date(2026, 5, 12, 12);
const saturday = new Date(2026, 5, 13, 12);
const sunday = new Date(2026, 5, 14, 12);

const NINE = 9 * 60;
const FIVE = 17 * 60;

function setWorkingHours(days: string, start: string, end: string) {
  state.prefs.values["calendar.work_days"] = days;
  state.prefs.values["calendar.work_start"] = start;
  state.prefs.values["calendar.work_end"] = end;
}

beforeEach(() => {
  state.prefs.reset();
  setWorkingHours("1,2,3,4,5", "09:00", "17:00");
});

describe("working hours with the default settings", () => {
  it("gives 09:00 to 17:00 from Monday to Friday", () => {
    expect(workingMinutes(monday)).toEqual({ from: NINE, to: FIVE });
    expect(workingMinutes(tuesday)).toEqual({ from: NINE, to: FIVE });
    expect(workingMinutes(friday)).toEqual({ from: NINE, to: FIVE });
  });

  it("gives no working time on Saturday and Sunday", () => {
    expect(workingMinutes(saturday)).toBeNull();
    expect(workingMinutes(sunday)).toBeNull();
    expect(isWorkingDay(saturday)).toBe(false);
    expect(isWorkingDay(sunday)).toBe(false);
  });
});

describe("working days from the setting", () => {
  it("follows a custom list of days", () => {
    setWorkingHours("2,4,7", "09:00", "17:00");
    expect(isWorkingDay(monday)).toBe(false);
    expect(isWorkingDay(tuesday)).toBe(true);
    expect(isWorkingDay(friday)).toBe(false);
    expect(workingMinutes(monday)).toBeNull();
    expect(workingMinutes(tuesday)).toEqual({ from: NINE, to: FIVE });
  });

  it("counts Sunday as day 7 and Saturday as day 6", () => {
    setWorkingHours("6,7", "09:00", "17:00");
    expect(isWorkingDay(saturday)).toBe(true);
    expect(isWorkingDay(sunday)).toBe(true);
    expect(isWorkingDay(monday)).toBe(false);
    expect(workingMinutes(sunday)).toEqual({ from: NINE, to: FIVE });
  });

  it("accepts every day of the week", () => {
    setWorkingHours("1,2,3,4,5,6,7", "09:00", "17:00");
    for (const day of [monday, saturday, sunday]) {
      expect(isWorkingDay(day)).toBe(true);
    }
  });
});

describe("working hours from the setting", () => {
  it("uses a custom start and end", () => {
    setWorkingHours("1,2,3,4,5", "08:30", "18:00");
    expect(workingMinutes(monday)).toEqual({ from: 8 * 60 + 30, to: 18 * 60 });
  });

  it("falls back to 09:00 to 17:00 when the end is before the start", () => {
    setWorkingHours("1,2,3,4,5", "17:00", "09:00");
    expect(workingMinutes(monday)).toEqual({ from: NINE, to: FIVE });
  });

  it("falls back when the start and end are the same time", () => {
    setWorkingHours("1,2,3,4,5", "12:00", "12:00");
    expect(workingMinutes(monday)).toEqual({ from: NINE, to: FIVE });
  });

  it("falls back for times that are not HH:MM", () => {
    for (const bad of ["", "24:00", "12:60", "9:00", "abc"]) {
      setWorkingHours("1,2,3,4,5", bad, "17:00");
      expect(workingMinutes(monday), bad).toEqual({ from: NINE, to: FIVE });
      setWorkingHours("1,2,3,4,5", "08:00", bad);
      expect(workingMinutes(monday), bad).toEqual({ from: NINE, to: FIVE });
    }
  });
});

describe("invalid day lists", () => {
  it("falls back to Monday to Friday", () => {
    for (const bad of ["", "0", "8", "1,1", "1, 2", "1,,2", "abc", "1,2,3,4,5,6,7,1"]) {
      setWorkingHours(bad, "09:00", "17:00");
      expect(isWorkingDay(monday), bad).toBe(true);
      expect(isWorkingDay(friday), bad).toBe(true);
      expect(isWorkingDay(saturday), bad).toBe(false);
      expect(isWorkingDay(sunday), bad).toBe(false);
    }
  });

  it("keeps a valid range when only the day list is invalid", () => {
    setWorkingHours("0", "08:30", "18:00");
    expect(workingMinutes(monday)).toEqual({ from: 8 * 60 + 30, to: 18 * 60 });
  });
});
