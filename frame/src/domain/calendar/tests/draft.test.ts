import { beforeAll, describe, expect, it } from "vitest";
import type { CalendarOccurrenceV1 } from "../../../shared/ipc/bindings";
import { meetingLink, place } from "$domain/calendar-agenda";
import {
  canMoveCalendar,
  editPolicy,
  eventKindOf,
  formForSlot,
  formFromEvent,
  formToDraft,
  inLocalTime,
  movedForm,
  moveStart,
  noRecurrence,
  wallClock,
} from "../draft";
import type { EventForm } from "../draft";

beforeAll(() => {
  process.env.TZ = "Europe/Berlin";
});

const base: EventForm = {
  calendarId: "cal",
  summary: "  Review  ",
  allDay: false,
  startDate: "2026-10-07",
  startTime: "09:00",
  endDate: "2026-10-07",
  endTime: "10:30",
  location: " Room 4 ",
  description: "Notes",
  recurrence: noRecurrence(),
  reminder: "15",
  url: null,
  moreReminders: [],
  zone: null,
};

const occurrence = (patch: Partial<CalendarOccurrenceV1> = {}): CalendarOccurrenceV1 => ({
  calendar_id: "cal",
  uid: "u1",
  recurrence_id: null,
  summary: "Review",
  description: "",
  location: "",
  start: "2026-10-07T09:00:00",
  end: "2026-10-07T10:00:00",
  all_day: false,
  tzid: null,
  color: null,
  status: "confirmed",
  recurring: false,
  read_only: false,
  url: null,
  organizer: null,
  attendees: [],
  reminders: [],
  ...patch,
});

describe("event drafts", () => {
  it("writes the times as they read in a picked zone (T-722)", () => {
    const result = formToDraft({ ...base, wallZone: "America/New_York" }, "Europe/Berlin");
    expect(result).toMatchObject({
      ok: true,
      draft: { start: "2026-10-07T09:00:00", end: "2026-10-07T10:30:00", tzid: "America/New_York" },
    });
    expect(formToDraft({ ...base, wallZone: "America/New_York", endTime: "08:00" })).toEqual({
      ok: false,
      error: "range",
    });
    // An unknown picked zone falls back to the usual way.
    const odd = formToDraft({ ...base, wallZone: "Mars/Olympus" }, "Europe/Berlin");
    expect(odd).toMatchObject({ ok: true, draft: { tzid: "Europe/Berlin" } });
  });

  it("draws a picked zone's times at this computer's wall clock (T-722)", () => {
    // 09:00 in New York on 7 October 2026 is 15:00 in Berlin.
    expect(inLocalTime({ ...base, wallZone: "America/New_York" })).toMatchObject({
      startDate: "2026-10-07",
      startTime: "15:00",
      endTime: "16:30",
      wallZone: null,
    });
    // Late evening in Los Angeles is the next morning in Berlin.
    expect(
      inLocalTime({
        ...base,
        startTime: "23:00",
        endTime: "23:30",
        wallZone: "America/Los_Angeles",
      }),
    ).toMatchObject({ startDate: "2026-10-08", startTime: "08:00" });
    expect(inLocalTime(base)).toBe(base);
  });

  it("writes timed events as wall-clock times in the zone", () => {
    expect(formToDraft(base, "Europe/Berlin")).toEqual({
      ok: true,
      draft: {
        summary: "Review",
        description: "Notes",
        location: "Room 4",
        start: "2026-10-07T09:00:00",
        end: "2026-10-07T10:30:00",
        all_day: false,
        tzid: "Europe/Berlin",
        rrule: null,
        recurrence: null,
        reminders: [15],
        url: null,
      },
    });
  });

  it("keeps the event's own zone and its further reminders", () => {
    const result = formToDraft(
      { ...base, zone: "America/New_York", moreReminders: [60] },
      "Europe/Berlin",
    );
    expect(result.ok && [result.draft.start, result.draft.tzid, result.draft.reminders]).toEqual([
      "2026-10-07T03:00:00",
      "America/New_York",
      [15, 60],
    ]);
    const odd = formToDraft({ ...base, zone: "Custom/Nowhere" }, "Europe/Berlin");
    expect(odd.ok && odd.draft.tzid).toBe("Europe/Berlin");
  });

  it("converts to another zone", () => {
    const result = formToDraft(base, "America/New_York");
    expect(result.ok && result.draft.start).toBe("2026-10-07T03:00:00");
  });

  it("keeps the wall clock on the daylight-saving day", () => {
    expect(wallClock(new Date(2026, 2, 29, 3, 30), "Europe/Berlin")).toBe("2026-03-29T03:30:00");
  });

  it("writes an all-day event with an exclusive end", () => {
    const result = formToDraft({ ...base, allDay: true, endDate: "2026-10-09" }, "Europe/Berlin");
    expect(result.ok && [result.draft.start, result.draft.end, result.draft.tzid]).toEqual([
      "2026-10-07",
      "2026-10-10",
      null,
    ]);
  });

  it("sends a structured recurrence and no RRULE", () => {
    const send = (patch: Partial<EventForm["recurrence"]>) => {
      const result = formToDraft({ ...base, recurrence: { ...noRecurrence(), ...patch } });
      return result.ok ? [result.draft.recurrence, result.draft.rrule] : result.error;
    };
    expect(send({})).toEqual([null, null]);
    expect(send({ freq: "daily" })).toEqual([{ freq: "daily", interval: 1 }, null]);
    expect(send({ freq: "weekly", interval: "2", byDay: ["MO", "WE"] })).toEqual([
      { freq: "weekly", interval: 2, by_day: ["MO", "WE"] },
      null,
    ]);
    expect(send({ freq: "monthly", ends: "count", count: "5" })).toEqual([
      { freq: "monthly", interval: 1, count: 5 },
      null,
    ]);
    expect(send({ freq: "yearly", ends: "until", until: "2027-01-01" })).toEqual([
      { freq: "yearly", interval: 1, until: "2027-01-01" },
      null,
    ]);
  });

  it("refuses an invalid interval, count or end date", () => {
    const send = (patch: Partial<EventForm["recurrence"]>) =>
      formToDraft({ ...base, recurrence: { ...noRecurrence(), freq: "daily", ...patch } });
    const refused = { ok: false, error: "recurrence" };
    expect(send({ interval: "0" })).toEqual(refused);
    expect(send({ interval: "1.5" })).toEqual(refused);
    expect(send({ interval: "1001" })).toEqual(refused);
    expect(send({ ends: "count", count: "" })).toEqual(refused);
    expect(send({ ends: "until", until: "" })).toEqual(refused);
    expect(send({ ends: "until", until: "2026-10-01" })).toEqual(refused);
  });

  it("keeps a custom rule through its RRULE", () => {
    const custom = formToDraft({
      ...base,
      recurrence: {
        ...noRecurrence(),
        freq: "custom",
        rrule: "FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU",
      },
    });
    expect(custom.ok && [custom.draft.recurrence, custom.draft.rrule]).toEqual([
      null,
      "FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU",
    ]);
  });

  it("edits monthly repeats by day of month or nth/last weekday and yearly by month and day", () => {
    const send = (patch: Partial<EventForm["recurrence"]>) =>
      formToDraft({ ...base, recurrence: { ...noRecurrence(), ...patch } });

    const byMonthDay = send({ freq: "monthly", monthMode: "day", monthDay: "15" });
    expect(byMonthDay.ok && byMonthDay.draft.recurrence).toEqual({
      freq: "monthly",
      interval: 1,
      by_month_day: [15],
    });

    const byNthWeekday = send({
      freq: "monthly",
      monthMode: "weekday",
      monthNth: "2",
      monthWeekday: "TU",
    });
    expect(byNthWeekday.ok && byNthWeekday.draft.recurrence).toEqual({
      freq: "monthly",
      interval: 1,
      by_day: ["2TU"],
    });

    const byLastWeekday = send({
      freq: "monthly",
      monthMode: "weekday",
      monthNth: "-1",
      monthWeekday: "FR",
    });
    expect(byLastWeekday.ok && byLastWeekday.draft.recurrence).toEqual({
      freq: "monthly",
      interval: 1,
      by_day: ["-1FR"],
    });

    const lastDay = send({ freq: "monthly", monthMode: "last_day" });
    expect(lastDay.ok && lastDay.draft.recurrence).toEqual({
      freq: "monthly",
      interval: 1,
      by_month_day: [-1],
    });

    const yearly = send({ freq: "yearly", yearMonth: "2", yearDay: "29" });
    expect(yearly.ok && yearly.draft.recurrence).toEqual({
      freq: "yearly",
      interval: 1,
      by_month: [2],
      by_month_day: [29],
    });
  });

  it("refuses invalid monthly, yearly and weekly day combinations", () => {
    const send = (patch: Partial<EventForm["recurrence"]>) =>
      formToDraft({ ...base, recurrence: { ...noRecurrence(), ...patch } });
    const refused = { ok: false, error: "recurrence" };

    expect(send({ freq: "monthly", monthMode: "day", monthDay: "0" })).toEqual(refused);
    expect(send({ freq: "monthly", monthMode: "day", monthDay: "32" })).toEqual(refused);
    expect(send({ freq: "monthly", monthMode: "day", monthDay: "-1" })).toEqual(refused);
    expect(send({ freq: "monthly", monthMode: "day", monthDay: "1.5" })).toEqual(refused);

    expect(
      send({ freq: "monthly", monthMode: "weekday", monthNth: "0", monthWeekday: "MO" }),
    ).toEqual(refused);
    expect(
      send({ freq: "monthly", monthMode: "weekday", monthNth: "-2", monthWeekday: "MO" }),
    ).toEqual(refused);
    expect(
      send({ freq: "monthly", monthMode: "weekday", monthNth: "6", monthWeekday: "MO" }),
    ).toEqual(refused);
    expect(
      send({ freq: "monthly", monthMode: "weekday", monthNth: "1", monthWeekday: "XX" }),
    ).toEqual(refused);

    expect(send({ freq: "yearly", yearMonth: "2", yearDay: "30" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "2", yearDay: "31" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "4", yearDay: "31" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "6", yearDay: "31" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "9", yearDay: "31" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "11", yearDay: "31" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "0", yearDay: "10" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "13", yearDay: "10" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "3", yearDay: "" })).toEqual(refused);
    expect(send({ freq: "yearly", yearMonth: "", yearDay: "15" })).toEqual(refused);

    expect(send({ freq: "weekly", byDay: ["XX"] })).toEqual(refused);
  });

  it("refuses an end before the start and a bad reminder", () => {
    expect(formToDraft({ ...base, endTime: "08:00" })).toEqual({ ok: false, error: "range" });
    expect(formToDraft({ ...base, startDate: "2026-02-31" })).toEqual({
      ok: false,
      error: "range",
    });
    expect(formToDraft({ ...base, allDay: true, endDate: "2026-10-06" })).toEqual({
      ok: false,
      error: "range",
    });
    expect(formToDraft({ ...base, reminder: "-5" })).toEqual({ ok: false, error: "reminder" });
    expect(formToDraft({ ...base, reminder: "1.5" })).toEqual({ ok: false, error: "reminder" });
    expect(formToDraft({ ...base, reminder: "" })).toMatchObject({
      ok: true,
      draft: { reminders: [] },
    });
  });

  it("round-trips an existing all-day event with an inclusive end date", () => {
    const event = place(occurrence({ all_day: true, start: "2026-10-07", end: "2026-10-09" }))!;
    const form = formFromEvent(event);
    expect([form.startDate, form.endDate]).toEqual(["2026-10-07", "2026-10-08"]);
    const result = formToDraft(form);
    expect(result.ok && result.draft.end).toBe("2026-10-09");
  });

  it("builds a slot form and moves an event keeping its length", () => {
    const slot = formForSlot("cal", new Date(2026, 9, 7, 14), new Date(2026, 9, 7, 15));
    expect([slot.startTime, slot.endTime, slot.allDay]).toEqual(["14:00", "15:00", false]);
    const event = place(occurrence({ start: "2026-10-07T23:00:00", end: "2026-10-08T00:30:00" }))!;
    const moved = movedForm(event, new Date(2026, 9, 9, 8, 15));
    expect([moved.startDate, moved.startTime, moved.endDate, moved.endTime]).toEqual([
      "2026-10-09",
      "08:15",
      "2026-10-09",
      "09:45",
    ]);
    const allDay = place(occurrence({ all_day: true, start: "2026-10-07", end: "2026-10-09" }))!;
    const shifted = movedForm(allDay, new Date(2026, 9, 10));
    expect([shifted.startDate, shifted.endDate]).toEqual(["2026-10-10", "2026-10-11"]);
  });
});

const series = (patch: Partial<CalendarOccurrenceV1> = {}) =>
  place(
    occurrence({
      recurring: true,
      recurrence_id: "2026-10-14T09:00:00",
      start: "2026-10-14T09:00:00",
      end: "2026-10-14T10:00:00",
      series_start: "2026-10-07T09:00:00",
      series_end: "2026-10-07T10:00:00",
      series_tzid: "Europe/Berlin",
      rrule: "FREQ=WEEKLY;BYDAY=WE;COUNT=8",
      recurrence: { freq: "weekly", interval: 1, count: 8, by_day: ["WE"] },
      ...patch,
    }),
  )!;

describe("repeating events", () => {
  it("edits the series from its own start and rule, or the occurrence from its own times", () => {
    const all = formFromEvent(series(), "all");
    expect([all.startDate, all.startTime, all.endTime, all.zone]).toEqual([
      "2026-10-07",
      "09:00",
      "10:00",
      "Europe/Berlin",
    ]);
    expect(all.recurrence).toMatchObject({
      freq: "weekly",
      interval: "1",
      ends: "count",
      count: "8",
      byDay: ["WE"],
    });
    const sent = formToDraft(all, "Europe/Berlin");
    expect(sent.ok && [sent.draft.start, sent.draft.recurrence]).toEqual([
      "2026-10-07T09:00:00",
      { freq: "weekly", interval: 1, count: 8, by_day: ["WE"] },
    ]);
    const one = formFromEvent(series(), "this");
    expect([one.startDate, one.recurrence.freq]).toEqual(["2026-10-14", "none"]);
  });

  it("shows a rule the form cannot express as custom, with its RRULE", () => {
    const form = formFromEvent(
      series({
        rrule: "FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU",
        recurrence: { freq: "monthly", interval: 1, custom: true },
      }),
      "all",
    );
    expect(form.recurrence).toMatchObject({
      freq: "custom",
      rrule: "FREQ=MONTHLY;BYSETPOS=-1;BYDAY=MO,TU",
    });

    const multiDay = formFromEvent(
      series({
        rrule: "FREQ=MONTHLY;BYMONTHDAY=1,15",
        recurrence: { freq: "monthly", interval: 1, by_month_day: [1, 15] },
      }),
      "all",
    );
    expect(multiDay.recurrence).toMatchObject({
      freq: "custom",
      rrule: "FREQ=MONTHLY;BYMONTHDAY=1,15",
    });
  });

  it("round-trips monthly and yearly rules through formFromEvent and formToDraft", () => {
    const monthlyDay = formFromEvent(
      series({
        rrule: "FREQ=MONTHLY;BYMONTHDAY=15",
        recurrence: { freq: "monthly", interval: 1, by_month_day: [15] },
      }),
      "all",
    );
    expect(monthlyDay.recurrence).toMatchObject({
      freq: "monthly",
      monthMode: "day",
      monthDay: "15",
    });
    expect(formToDraft(monthlyDay, "Europe/Berlin")).toMatchObject({
      ok: true,
      draft: { recurrence: { freq: "monthly", interval: 1, by_month_day: [15] } },
    });

    const monthlyLast = formFromEvent(
      series({
        rrule: "FREQ=MONTHLY;BYDAY=-1FR",
        recurrence: { freq: "monthly", interval: 1, by_day: ["-1FR"] },
      }),
      "all",
    );
    expect(monthlyLast.recurrence).toMatchObject({
      freq: "monthly",
      monthMode: "weekday",
      monthNth: "-1",
      monthWeekday: "FR",
    });
    expect(formToDraft(monthlyLast, "Europe/Berlin")).toMatchObject({
      ok: true,
      draft: { recurrence: { freq: "monthly", interval: 1, by_day: ["-1FR"] } },
    });

    const yearly = formFromEvent(
      series({
        rrule: "FREQ=YEARLY;BYMONTH=10;BYMONTHDAY=7",
        recurrence: { freq: "yearly", interval: 1, by_month: [10], by_month_day: [7] },
      }),
      "all",
    );
    expect(yearly.recurrence).toMatchObject({
      freq: "yearly",
      yearMonth: "10",
      yearDay: "7",
    });
    expect(formToDraft(yearly, "Europe/Berlin")).toMatchObject({
      ok: true,
      draft: { recurrence: { freq: "yearly", interval: 1, by_month: [10], by_month_day: [7] } },
    });
  });

  it("moves the series by the distance the occurrence moved", () => {
    const moved = movedForm(series(), new Date(2026, 9, 15, 11, 30), "all");
    expect([moved.startDate, moved.startTime, moved.endDate, moved.endTime]).toEqual([
      "2026-10-08",
      "11:30",
      "2026-10-08",
      "12:30",
    ]);
    const one = movedForm(series(), new Date(2026, 9, 15, 11, 30), "this");
    expect([one.startDate, one.startTime]).toEqual(["2026-10-15", "11:30"]);
  });

  it("moves an all-day series by days only", () => {
    const allDay = series({
      all_day: true,
      start: "2026-10-14",
      end: "2026-10-15",
      series_start: "2026-10-07",
      series_end: "2026-10-08",
      series_tzid: null,
    });
    const moved = movedForm(allDay, new Date(2026, 9, 16), "all");
    expect([moved.startDate, moved.endDate]).toEqual(["2026-10-09", "2026-10-09"]);
  });

  it("only treats read-only calendars as not editable", () => {
    expect(editPolicy(occurrence())).toBe("edit");
    expect(editPolicy(occurrence({ recurring: true }))).toBe("edit");
    expect(editPolicy(occurrence({ read_only: true, recurring: true }))).toBe("read-only");
  });

  it("uses noRecurrence when editing all events of a series without a master", () => {
    const msSeries = place(
      occurrence({
        recurring: true,
        recurrence_id: "2026-10-14T09:00:00Z",
        start: "2026-10-14T09:00:00Z",
        end: "2026-10-14T10:00:00Z",
        series_start: null,
        series_end: null,
        rrule: null,
        recurrence: null,
      }),
    )!;
    const form = formFromEvent(msSeries, "all");
    expect(form.recurrence).toEqual(noRecurrence());
    const sent = formToDraft(form, "Europe/Berlin");
    expect(sent.ok && [sent.draft.rrule, sent.draft.recurrence]).toEqual([null, null]);
  });
});

describe("meeting links", () => {
  const link = (patch: Partial<CalendarOccurrenceV1>) => meetingLink(occurrence(patch));

  it("finds Teams, Meet and Zoom links in the url, location or notes", () => {
    expect(link({ url: "https://teams.microsoft.com/l/meetup-join/19%3a123/0?x=1" })?.service).toBe(
      "teams",
    );
    expect(link({ location: "https://meet.google.com/abc-defg-hij" })?.service).toBe("meet");
    expect(link({ description: "Join: https://us02web.zoom.us/j/12345?pwd=abc." })?.url).toBe(
      "https://us02web.zoom.us/j/12345?pwd=abc",
    );
  });

  it("ignores other addresses, lookalike hosts and insecure links", () => {
    expect(link({ location: "https://example.com/j/1" })).toBeNull();
    expect(link({ location: "https://zoom.us.evil.example/j/1" })).toBeNull();
    expect(link({ location: "http://meet.google.com/abc-defg-hij" })).toBeNull();
    expect(link({ location: "https://teams.microsoft.com/" })).toBeNull();
    expect(link({})).toBeNull();
  });
});

describe("moving to another calendar (T-723)", () => {
  it("is allowed for a plain event of one's own, nothing else", () => {
    expect(canMoveCalendar(occurrence())).toBe(true);
    expect(canMoveCalendar(occurrence({ read_only: true }))).toBe(false);
    expect(canMoveCalendar(occurrence({ recurring: true }))).toBe(false);
    expect(
      canMoveCalendar(
        occurrence({ organizer: { email: "boss@example.org", name: null, partstat: "accepted" } }),
      ),
    ).toBe(false);
    expect(
      canMoveCalendar(
        occurrence({ attendees: [{ email: "ann@example.org", name: null, partstat: "accepted" }] }),
      ),
    ).toBe(false);
  });
});

describe("away and focus events (T-721)", () => {
  it("reads the kind from an occurrence and sends it back", () => {
    expect(eventKindOf(occurrence())).toBe("default");
    expect(eventKindOf(occurrence({ kind: "out_of_office" }))).toBe("out_of_office");
    expect(eventKindOf(occurrence({ kind: "focus_time" }))).toBe("focus_time");
    expect(eventKindOf(occurrence({ kind: "workingLocation" }))).toBe("default");
    const placed = place(occurrence({ kind: "focus_time" }))!;
    const form = formFromEvent(placed);
    expect(form.kind).toBe("focus_time");
    const result = formToDraft(form);
    expect(result.ok && result.draft.kind).toBe("focus_time");
  });

  it("leaves the kind out of a new event's draft until one is picked", () => {
    const form = formForSlot("cal", new Date(2026, 0, 13, 9), new Date(2026, 0, 13, 10));
    const result = formToDraft(form);
    expect(result.ok && "kind" in result.draft).toBe(false);
    const away = formToDraft({ ...form, kind: "out_of_office" });
    expect(away.ok && away.draft.kind).toBe("out_of_office");
  });
});

describe("guests (T-718)", () => {
  it("sends the guest list only once it was changed", () => {
    const placed = place(
      occurrence({ attendees: [{ email: "bob@example.com", name: null, partstat: "accepted" }] }),
    )!;
    const form = formFromEvent(placed);
    expect(form.guests).toEqual(["bob@example.com"]);
    const untouched = formToDraft(form);
    expect(untouched.ok && "attendees" in untouched.draft).toBe(false);
    const changed = formToDraft({ ...form, guests: [], guestsEdited: true });
    expect(changed.ok && changed.draft.attendees).toEqual([]);
  });
});

describe("moveStart", () => {
  it("moves the end by the same amount when the start date moves forward or back", () => {
    const forward = moveStart(base, { date: "2026-10-21" });
    expect(forward).toMatchObject({
      startDate: "2026-10-21",
      startTime: "09:00",
      endDate: "2026-10-21",
      endTime: "10:30",
    });
    const back = moveStart(forward, { date: "2026-09-30" });
    expect(back).toMatchObject({ endDate: "2026-09-30", endTime: "10:30" });
  });

  it("keeps a multi-day length across a month end", () => {
    const long = { ...base, endDate: "2026-10-09", endTime: "08:00" };
    expect(moveStart(long, { date: "2026-10-30" })).toMatchObject({
      endDate: "2026-11-01",
      endTime: "08:00",
    });
  });

  it("keeps the minutes between start and end when the start time passes midnight", () => {
    const moved = moveStart(base, { time: "23:30" });
    expect(moved).toMatchObject({
      startDate: "2026-10-07",
      startTime: "23:30",
      endDate: "2026-10-08",
      endTime: "01:00",
    });
    expect(moveStart(moved, { time: "00:15" })).toMatchObject({
      endDate: "2026-10-07",
      endTime: "01:45",
    });
  });

  it("keeps the length over a clock change, on the wall clock", () => {
    const night = { ...base, startDate: "2026-10-24", endDate: "2026-10-25", endTime: "09:00" };
    expect(moveStart(night, { date: "2026-10-25" })).toMatchObject({
      startDate: "2026-10-25",
      endDate: "2026-10-26",
      endTime: "09:00",
    });
  });

  it("keeps the day count of an all-day event", () => {
    const allDay = { ...base, allDay: true, endDate: "2026-10-09" };
    expect(moveStart(allDay, { date: "2026-11-26" })).toMatchObject({
      startDate: "2026-11-26",
      endDate: "2026-11-28",
      endTime: "10:30",
    });
    expect(moveStart({ ...allDay, endDate: "2026-10-07" }, { date: "2026-12-31" })).toMatchObject({
      endDate: "2026-12-31",
    });
  });

  it("never leaves the end before the start", () => {
    const wrong = { ...base, endDate: "2026-10-01" };
    expect(moveStart(wrong, { date: "2026-10-07" })).toMatchObject({
      endDate: "2026-10-07",
      endTime: "09:00",
    });
    const unreadable = { ...base, startDate: "" };
    expect(moveStart(unreadable, { date: "2026-12-01" })).toMatchObject({
      startDate: "2026-12-01",
      endDate: "2026-12-01",
      endTime: "09:00",
    });
  });

  it("changes only the start when a field cannot be read yet", () => {
    expect(moveStart(base, { date: "" })).toMatchObject({
      startDate: "",
      endDate: "2026-10-07",
      endTime: "10:30",
    });
    expect(moveStart(base, { date: "0002-10-07" })).toMatchObject({
      endDate: "2026-10-07",
    });
    expect(moveStart({ ...base, endTime: "" }, { time: "10:00" })).toMatchObject({
      startTime: "10:00",
      endTime: "",
    });
  });

  it("leaves a saved event's draft valid", () => {
    const moved = moveStart(base, { date: "2026-11-26", time: "18:00" });
    const result = formToDraft(moved, "Europe/Berlin");
    expect(result).toMatchObject({
      ok: true,
      draft: { start: "2026-11-26T18:00:00", end: "2026-11-26T19:30:00" },
    });
  });
});
