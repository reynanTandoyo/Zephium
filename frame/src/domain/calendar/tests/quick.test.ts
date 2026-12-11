import { describe, expect, it } from "vitest";
import { parseQuick, type QuickSlot } from "../quick";

// Wednesday 10 June 2026, 08:15.
const now = new Date(2026, 5, 10, 8, 15);
// The slot clicked: Thursday 11 June, 14:00 to 15:00.
const slot: QuickSlot = {
  start: new Date(2026, 5, 11, 14),
  end: new Date(2026, 5, 11, 15),
  allDay: false,
};
const read = (text: string, from: QuickSlot = slot) => parseQuick(text, from, now);
const local = (y: number, m: number, d: number, h = 0, min = 0) => new Date(y, m - 1, d, h, min);

describe("quick add (T-719)", () => {
  it("keeps the clicked slot when the text names no time", () => {
    expect(read("Dentist")).toEqual({
      title: "Dentist",
      allDay: false,
      start: slot.start,
      end: slot.end,
    });
  });

  it("reads days relative to today", () => {
    expect(read("Lunch tomorrow 1pm")).toEqual({
      title: "Lunch",
      allDay: false,
      start: local(2026, 6, 11, 13),
      end: local(2026, 6, 11, 14),
    });
    expect(read("Call today at 9:30am").start).toEqual(local(2026, 6, 10, 9, 30));
    expect(read("Movie day after tomorrow 8pm").start).toEqual(local(2026, 6, 12, 20));
    expect(read("Gym in 3 days").start).toEqual(local(2026, 6, 13, 14));
    expect(read("Dinner tonight")).toMatchObject({
      title: "Dinner",
      start: local(2026, 6, 10, 19),
    });
  });

  it("reads weekdays: a bare one may be today, a next one never is", () => {
    expect(read("Standup wednesday 10:00").start).toEqual(local(2026, 6, 10, 10));
    expect(read("Standup next wednesday 10:00").start).toEqual(local(2026, 6, 17, 10));
    expect(read("Review on fri 3pm")).toMatchObject({
      title: "Review",
      start: local(2026, 6, 12, 15),
    });
    expect(read("Brunch sun")).toMatchObject({ title: "Brunch", start: local(2026, 6, 14, 14) });
  });

  it("reads dates, moving one already past to next year", () => {
    expect(read("Party june 24th 7pm").start).toEqual(local(2026, 6, 24, 19));
    expect(read("Party 24 dec").start).toEqual(local(2026, 12, 24, 14));
    expect(read("Taxes on the 5th of april").start).toEqual(local(2027, 4, 5, 14));
    expect(read("Trip 2026-08-01 at 06:45").start).toEqual(local(2026, 8, 1, 6, 45));
    // Not a real day: it stays in the title.
    expect(read("Trip 2026-02-30").title).toBe("Trip 2026-02-30");
    expect(read("Trip feb 30")).toMatchObject({ title: "Trip feb 30", start: slot.start });
  });

  it("reads ranges and lengths", () => {
    expect(read("Review friday 3-4:30pm")).toEqual({
      title: "Review",
      allDay: false,
      start: local(2026, 6, 12, 15),
      end: local(2026, 6, 12, 16, 30),
    });
    expect(read("Workshop 11-1pm")).toMatchObject({
      start: local(2026, 6, 11, 11),
      end: local(2026, 6, 11, 13),
    });
    expect(read("Shift from 22:00 to 02:00")).toMatchObject({
      start: local(2026, 6, 11, 22),
      end: local(2026, 6, 12, 2),
    });
    expect(read("Focus at 3 for 2h")).toMatchObject({
      title: "Focus",
      start: local(2026, 6, 11, 15),
      end: local(2026, 6, 11, 17),
    });
    expect(read("Chat at noon for half an hour").end).toEqual(local(2026, 6, 11, 12, 30));
    expect(read("Sync for 45 min").end).toEqual(local(2026, 6, 11, 14, 45));
  });

  it("makes whole-day events", () => {
    expect(read("Offsite tomorrow all day")).toEqual({
      title: "Offsite",
      allDay: true,
      start: local(2026, 6, 11),
      end: local(2026, 6, 12),
    });
    const daySlot = { start: local(2026, 6, 11), end: local(2026, 6, 13), allDay: true };
    expect(read("Holiday", daySlot)).toEqual({ title: "Holiday", ...daySlot });
    expect(read("Holiday at 10am", daySlot)).toMatchObject({
      allDay: false,
      start: local(2026, 6, 11, 10),
    });
  });

  it("leaves numbers that are not times in the title", () => {
    expect(read("Team 2 planning").title).toBe("Team 2 planning");
    expect(read("Read chapters 3-4").title).toBe("Read chapters 3-4");
    expect(read("Buy 25 eggs at 13:00")).toMatchObject({
      title: "Buy 25 eggs",
      start: local(2026, 6, 11, 13),
    });
    expect(read("")).toMatchObject({ title: "", start: slot.start });
  });
});
