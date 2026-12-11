import type {
  CalendarEventDraftV1,
  CalendarOccurrenceV1,
  CalendarRecurrenceV1,
} from "$shared/ipc/bindings";
import {
  addDays,
  dayKey,
  dayNumber,
  parseCalendarTime,
  parseDayKey,
  startOfDay,
  timeKey,
} from "$domain/calendar-agenda";
import type { PlacedEvent } from "$domain/calendar-agenda";

const FREQUENCIES = ["none", "daily", "weekly", "monthly", "yearly"] as const;
type Frequency = (typeof FREQUENCIES)[number];
export const WEEKDAYS = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] as const;
const ORDINALS = ["1", "2", "3", "4", "5", "-1"] as const;
type Ordinal = (typeof ORDINALS)[number];

/** Maximum valid day of month for `month` (`1`..`12`), allowing Feb 29. */
export function maxDaysInMonth(month: number): number {
  if (month === 2) return 29;
  if (month === 4 || month === 6 || month === 9 || month === 11) return 30;
  return 31;
}

/** The repeat rule as the form edits it. `custom` rules (parts the structured
 *  form cannot express) are shown read-only and sent back as their RRULE. */
export type RecurrenceForm = {
  freq: Frequency | "custom";
  /** Every n-th period, as typed. */
  interval: string;
  ends: "never" | "count" | "until";
  count: string;
  /** `YYYY-MM-DD`. */
  until: string;
  /** Weekdays of a weekly rule (`MO`..`SU`); empty means the start's weekday. */
  byDay: string[];
  /** Monthly repeat kind: on a day of the month, last day of month, or on an nth weekday. */
  monthMode: "day" | "weekday" | "last_day";
  /** Day of month for a monthly rule (`1`..`31`), or empty for the start's day. */
  monthDay: string;
  /** Ordinal for a monthly nth-weekday rule (`1`..`5` or `-1` for last). */
  monthNth: string;
  /** Weekday for a monthly nth-weekday rule (`MO`..`SU`). */
  monthWeekday: string;
  /** Month for a yearly rule (`1`..`12`), or empty for the start's month. */
  yearMonth: string;
  /** Day of month for a yearly rule (`1`..`31`), or empty for the start's day. */
  yearDay: string;
  /** The stored RRULE of a custom rule. */
  rrule: string | null;
};

export const noRecurrence = (): RecurrenceForm => ({
  freq: "none",
  interval: "1",
  ends: "never",
  count: "10",
  until: "",
  byDay: [],
  monthMode: "day",
  monthDay: "",
  monthNth: "1",
  monthWeekday: "MO",
  yearMonth: "",
  yearDay: "",
  rrule: null,
});

/** Which events an edit, move or delete of a repeating event applies to. */
export type Scope = "this" | "all";

/** What time an event blocks (T-721): an ordinary event, away, or kept for
 *  focused work. */
export type EventKind = "default" | "out_of_office" | "focus_time";

/** The kind of an occurrence; an unknown name reads as an ordinary event. */
export function eventKindOf(occurrence: Pick<CalendarOccurrenceV1, "kind">): EventKind {
  return occurrence.kind === "out_of_office" || occurrence.kind === "focus_time"
    ? occurrence.kind
    : "default";
}

/** What the person edits. Dates are `YYYY-MM-DD` and times `HH:MM`, both local.
 *  An all-day event's end date is the last day it covers (inclusive), unlike
 *  the wire, whose end is exclusive. */
export type EventForm = {
  calendarId: string;
  summary: string;
  allDay: boolean;
  startDate: string;
  startTime: string;
  endDate: string;
  endTime: string;
  location: string;
  description: string;
  recurrence: RecurrenceForm;
  /** Minutes before the start; empty for no reminder. */
  reminder: string;
  /** Kept as it was: the form has no field for it. */
  url: string | null;
  /** Further reminders after the first, kept as they were. */
  moreReminders: number[];
  /** The event's own IANA zone, kept so a repeating event holds its hour. */
  zone: string | null;
  /** Set when the person picked a time zone (T-722): the dates and times
   *  above are then that zone's wall clock, not this computer's. */
  wallZone?: string | null;
  /** Out of office or focus time; absent keeps the event's kind. */
  kind?: EventKind;
  /** Guest addresses (T-718), sent only once the person changed them. */
  guests?: string[];
  guestsEdited?: boolean;
};

const localZone = (): string => {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
};

/** A new event on `start`..`end`. */
export function formForSlot(calendarId: string, start: Date, end: Date, allDay = false): EventForm {
  return {
    calendarId,
    summary: "",
    allDay,
    startDate: dayKey(start),
    startTime: timeKey(start),
    endDate: dayKey(allDay ? addDays(end, -1) : end),
    endTime: timeKey(end),
    location: "",
    description: "",
    recurrence: noRecurrence(),
    reminder: "",
    url: null,
    moreReminders: [],
    zone: null,
  };
}

function recurrenceFormOf(occurrence: CalendarOccurrenceV1): RecurrenceForm {
  const rule: CalendarRecurrenceV1 | null | undefined = occurrence.recurrence;
  if (!occurrence.recurring) return noRecurrence();
  const custom = (): RecurrenceForm => ({
    ...noRecurrence(),
    freq: "custom",
    rrule: occurrence.rrule ?? null,
  });
  if (!rule || rule.custom || !FREQUENCIES.includes(rule.freq as Frequency)) return custom();
  const byDay = rule.by_day ?? [];
  const byMonthDay = rule.by_month_day ?? [];
  const byMonth = rule.by_month ?? [];
  let monthMode: RecurrenceForm["monthMode"] = "day";
  let monthDay = "";
  let monthNth = "1";
  let monthWeekday = "MO";
  let yearMonth = "";
  let yearDay = "";
  if (rule.freq === "monthly") {
    if (
      byMonth.length > 0 ||
      byDay.length > 1 ||
      byMonthDay.length > 1 ||
      (byDay.length > 0 && byMonthDay.length > 0)
    ) {
      return custom();
    }
    if (byMonthDay.length === 1) {
      const d = byMonthDay[0]!;
      if (d === -1) {
        monthMode = "last_day";
      } else {
        if (!Number.isInteger(d) || d < 1 || d > 31) return custom();
        monthDay = String(d);
      }
    } else if (byDay.length === 1) {
      const match = /^([+-]?[1-5])(MO|TU|WE|TH|FR|SA|SU)$/iu.exec(byDay[0]!.trim());
      if (!match) return custom();
      const nth = match[1]!.replace(/^\+/u, "");
      const weekday = match[2]!.toUpperCase();
      if (!ORDINALS.includes(nth as Ordinal)) return custom();
      monthMode = "weekday";
      monthNth = nth;
      monthWeekday = weekday;
    }
  } else if (rule.freq === "yearly") {
    if (byDay.length > 0 || byMonth.length > 1 || byMonthDay.length > 1) return custom();
    const m = byMonth[0];
    const d = byMonthDay[0];
    if (m !== undefined && (!Number.isInteger(m) || m < 1 || m > 12)) return custom();
    if (d !== undefined && (!Number.isInteger(d) || d < 1 || d > 31)) return custom();
    if (m !== undefined && d !== undefined && d > maxDaysInMonth(m)) return custom();
    yearMonth = m !== undefined ? String(m) : "";
    yearDay = d !== undefined ? String(d) : "";
  }
  const until = rule.until ? rule.until.slice(0, 10) : "";
  return {
    ...noRecurrence(),
    freq: rule.freq as Frequency,
    interval: String(rule.interval),
    ends: rule.count ? "count" : until ? "until" : "never",
    count: rule.count ? String(rule.count) : "10",
    until,
    byDay: rule.freq === "weekly" ? byDay : [],
    monthMode,
    monthDay,
    monthNth,
    monthWeekday,
    yearMonth,
    yearDay,
    rrule: occurrence.rrule ?? null,
  };
}

/** An existing event as a form. For a repeating event, `all` edits the
 *  series (its own start, end, zone and rule); `this` edits the one
 *  occurrence, whose repeat rule is not editable. */
export function formFromEvent(event: PlacedEvent, scope: Scope = "this"): EventForm {
  const { occurrence } = event;
  const series =
    scope === "all" && occurrence.recurring && occurrence.series_start && occurrence.series_end
      ? {
          start: parseCalendarTime(occurrence.series_start),
          end: parseCalendarTime(occurrence.series_end),
        }
      : null;
  const start = series?.start ?? event.start;
  const end = series?.end ?? event.end;
  const lastDay = event.allDay ? addDays(end, -1) : end;
  return {
    calendarId: occurrence.calendar_id,
    summary: occurrence.summary,
    allDay: event.allDay,
    startDate: dayKey(start),
    startTime: timeKey(start),
    endDate: dayKey(event.allDay ? (lastDay.getTime() < start.getTime() ? start : lastDay) : end),
    endTime: timeKey(end),
    location: occurrence.location,
    description: occurrence.description,
    recurrence:
      scope === "all" && occurrence.series_start ? recurrenceFormOf(occurrence) : noRecurrence(),
    reminder: occurrence.reminders.length > 0 ? String(occurrence.reminders[0]) : "",
    url: occurrence.url,
    moreReminders: occurrence.reminders.slice(1),
    zone: (series ? occurrence.series_tzid : occurrence.tzid) ?? occurrence.tzid,
    kind: eventKindOf(occurrence),
    guests: occurrence.attendees.map((person) => person.email),
  };
}

/** What can be done to an occurrence: change it, or only look at it. Repeating
 *  events are changed through a {@link Scope} the person picks first. */
export type EditPolicy = "edit" | "read-only";

export function editPolicy(occurrence: CalendarOccurrenceV1): EditPolicy {
  return occurrence.read_only ? "read-only" : "edit";
}

/** An event can move to another calendar (T-723) only when a copy there loses
 *  nothing: it does not repeat (exceptions would be lost) and has no
 *  organizer or attendees (an invitation belongs to its calendar). */
export function canMoveCalendar(occurrence: CalendarOccurrenceV1): boolean {
  return (
    !occurrence.read_only &&
    !occurrence.recurring &&
    occurrence.organizer === null &&
    occurrence.attendees.length === 0
  );
}

export type FormError = "range" | "reminder" | "recurrence";

const parseTime = (value: string): { hours: number; minutes: number } | null => {
  const match = /^(\d{2}):(\d{2})$/u.exec(value);
  if (!match) return null;
  const [hours, minutes] = [Number(match[1]), Number(match[2])];
  return hours < 24 && minutes < 60 ? { hours, minutes } : null;
};

/** Local date and time fields as an instant. */
function formDate(date: string, time: string): Date | null {
  const day = parseDayKey(date);
  const clock = parseTime(time);
  if (!day || !clock) return null;
  return new Date(day.getFullYear(), day.getMonth(), day.getDate(), clock.hours, clock.minutes);
}

/** The instant at which the wall clock in `zone` reads `date` `time`; null
 *  for a time that cannot be read. A time skipped by a clock change lands
 *  just after it. */
function instantIn(date: string, time: string, zone: string): Date | null {
  const local = formDate(date, time);
  if (!local || !knownZone(zone)) return null;
  const wanted = Date.UTC(
    local.getFullYear(),
    local.getMonth(),
    local.getDate(),
    local.getHours(),
    local.getMinutes(),
  );
  const reads = (instant: number) => {
    const text = wallClock(new Date(instant), zone);
    const [day, clock] = text.split("T") as [string, string];
    const [year, month, dayOfMonth] = day.split("-").map(Number) as [number, number, number];
    const [hours, minutes] = clock.split(":").map(Number) as [number, number];
    return Date.UTC(year, month - 1, dayOfMonth, hours, minutes);
  };
  let guess = wanted;
  for (let round = 0; round < 3; round += 1) {
    const off = reads(guess) - wanted;
    if (off === 0) break;
    guess -= off;
  }
  return new Date(guess);
}

/** `form` with its dates and times as this computer's wall clock, for
 *  drawing; a form without a picked zone comes back as it is. */
export function inLocalTime(form: EventForm): EventForm {
  const zone = knownZone(form.wallZone ?? null);
  if (!zone || form.allDay) return form;
  const start = instantIn(form.startDate, form.startTime, zone);
  const end = instantIn(form.endDate, form.endTime, zone);
  if (!start || !end) return form;
  return {
    ...form,
    startDate: dayKey(start),
    startTime: timeKey(start),
    endDate: dayKey(end),
    endTime: timeKey(end),
    wallZone: null,
  };
}

/** `YYYY-MM-DDTHH:MM:SS` as the wall clock in `zone` reads at `instant`. */
export function wallClock(instant: Date, zone: string): string {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: zone,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).formatToParts(instant);
  const part = (type: string) => parts.find((entry) => entry.type === type)?.value ?? "00";
  return `${part("year").padStart(4, "0")}-${part("month")}-${part("day")}T${part("hour")}:${part("minute")}:${part("second")}`;
}

/** `zone` when the runtime knows it, so an odd zone name never breaks saving. */
function knownZone(zone: string | null): string | null {
  if (!zone) return null;
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: zone });
    return zone;
  } catch {
    return null;
  }
}

const whole = (value: string, max: number): number | null => {
  const text = String(value).trim();
  const number = Number(text);
  return text !== "" && Number.isInteger(number) && number >= 1 && number <= max ? number : null;
};

/** The wire description of the rule, `null` for none, or null when invalid. A
 *  custom rule is sent back through `rrule` untouched. */
function recurrenceDraft(
  form: RecurrenceForm,
  startDate: string,
): { recurrence: CalendarRecurrenceV1 | null; rrule: string | null } | null {
  if (form.freq === "none") return { recurrence: null, rrule: null };
  if (form.freq === "custom") return { recurrence: null, rrule: form.rrule };
  const interval = whole(form.interval, 1000);
  if (interval === null) return null;
  const rule: CalendarRecurrenceV1 = { freq: form.freq, interval };
  if (form.ends === "count") {
    const count = whole(form.count, 1000);
    if (count === null) return null;
    rule.count = count;
  } else if (form.ends === "until") {
    const until = parseDayKey(form.until);
    const first = parseDayKey(startDate);
    if (!until || (first && until.getTime() < first.getTime())) return null;
    rule.until = dayKey(until);
  }
  if (form.freq === "weekly") {
    if (form.byDay.some((day) => !WEEKDAYS.includes(day as (typeof WEEKDAYS)[number]))) return null;
    rule.by_day = form.byDay;
  } else if (form.freq === "monthly") {
    if (form.monthMode === "day") {
      if (form.monthDay.trim() !== "") {
        const day = whole(form.monthDay, 31);
        if (day === null) return null;
        rule.by_month_day = [day];
      }
    } else if (form.monthMode === "last_day") {
      rule.by_month_day = [-1];
    } else if (form.monthMode === "weekday") {
      const nth = form.monthNth.trim();
      const weekday = form.monthWeekday.trim().toUpperCase();
      if (
        !ORDINALS.includes(nth as Ordinal) ||
        !WEEKDAYS.includes(weekday as (typeof WEEKDAYS)[number])
      )
        return null;
      rule.by_day = [`${nth}${weekday}`];
    } else {
      return null;
    }
  } else if (form.freq === "yearly") {
    const monthText = form.yearMonth.trim();
    const dayText = form.yearDay.trim();
    if (monthText !== "" || dayText !== "") {
      const month = whole(monthText, 12);
      if (month === null) return null;
      const day = whole(dayText, maxDaysInMonth(month));
      if (day === null) return null;
      rule.by_month = [month];
      rule.by_month_day = [day];
    }
  }
  return { recurrence: rule, rrule: null };
}

/** The draft to send, or why the form cannot be saved. Timed events are
 *  written as wall-clock times in `zone` so a repeating event keeps its hour
 *  across daylight-saving changes. */
export function formToDraft(
  form: EventForm,
  fallbackZone = localZone(),
): { ok: true; draft: CalendarEventDraftV1 } | { ok: false; error: FormError } {
  const minutes = form.reminder.trim() === "" ? null : Number(form.reminder);
  if (minutes !== null && (!Number.isInteger(minutes) || minutes < 0 || minutes > 40_320))
    return { ok: false, error: "reminder" };
  const reminders = minutes === null ? [...form.moreReminders] : [minutes, ...form.moreReminders];
  const repeat = recurrenceDraft(form.recurrence, form.startDate);
  if (!repeat) return { ok: false, error: "recurrence" };
  const base = {
    summary: form.summary.trim(),
    description: form.description,
    location: form.location.trim(),
    all_day: form.allDay,
    rrule: repeat.rrule,
    recurrence: repeat.recurrence,
    reminders,
    url: form.url,
    ...(form.kind ? { kind: form.kind } : {}),
    ...(form.guestsEdited ? { attendees: [...(form.guests ?? [])] } : {}),
  };
  if (form.allDay) {
    const first = parseDayKey(form.startDate);
    const last = parseDayKey(form.endDate);
    if (!first || !last || last.getTime() < first.getTime()) return { ok: false, error: "range" };
    return {
      ok: true,
      draft: {
        ...base,
        start: dayKey(first),
        end: dayKey(addDays(startOfDay(last), 1)),
        tzid: null,
      },
    };
  }
  const picked = knownZone(form.wallZone ?? null);
  if (picked) {
    // The times were written in the picked zone: they go out as they are.
    const start = instantIn(form.startDate, form.startTime, picked);
    const end = instantIn(form.endDate, form.endTime, picked);
    if (!start || !end || end.getTime() < start.getTime()) return { ok: false, error: "range" };
    return {
      ok: true,
      draft: {
        ...base,
        start: wallClock(start, picked),
        end: wallClock(end, picked),
        tzid: picked,
      },
    };
  }
  const zone = knownZone(form.zone) ?? fallbackZone;
  const start = formDate(form.startDate, form.startTime);
  const end = formDate(form.endDate, form.endTime);
  if (!start || !end || end.getTime() < start.getTime()) return { ok: false, error: "range" };
  return {
    ok: true,
    draft: { ...base, start: wallClock(start, zone), end: wallClock(end, zone), tzid: zone },
  };
}

/** A date and time as whole minutes on a wall clock that has no daylight-saving
 *  changes, so a length is the same minutes in any zone. Null for fields that
 *  cannot be read or a year too short to be meant (`0002` while typing one). */
function wallMinutes(date: string, time: string): number | null {
  const day = parseDayKey(date);
  const clock = parseTime(time);
  if (!day || !clock || day.getFullYear() < 1000) return null;
  return (
    Date.UTC(day.getFullYear(), day.getMonth(), day.getDate(), clock.hours, clock.minutes) / 60_000
  );
}

/** The date and time of whole wall-clock minutes, as the form writes them. */
function fromWallMinutes(minutes: number): { date: string; time: string } {
  const at = new Date(minutes * 60_000);
  const pad = (value: number, width = 2) => String(value).padStart(width, "0");
  return {
    date: `${pad(at.getUTCFullYear(), 4)}-${pad(at.getUTCMonth() + 1)}-${pad(at.getUTCDate())}`,
    time: `${pad(at.getUTCHours())}:${pad(at.getUTCMinutes())}`,
  };
}

/** `form` with its start changed to `change.date` and/or `change.time`, and the
 *  end moved by the same amount so the length stays: the exact minutes of a
 *  timed event (across midnight, month ends and clock changes, on the wall
 *  clock the form is written in), the day count of an all-day one. The end is
 *  never before the start: an end that was already before it comes out equal
 *  to it. When the old start cannot be read there is no length to keep, so only
 *  the start changes (and the end is raised to it if it would come before). */
export function moveStart(form: EventForm, change: { date?: string; time?: string }): EventForm {
  const startDate = change.date ?? form.startDate;
  const startTime = change.time ?? form.startTime;
  const next = { ...form, startDate, startTime };
  const at = (date: string, clock: string) => wallMinutes(date, form.allDay ? "00:00" : clock);
  const from = at(form.startDate, form.startTime);
  const to = at(form.endDate, form.endTime);
  const start = at(startDate, startTime);
  if (start === null || to === null) return next;
  const length = from === null ? Math.max(0, to - start) : Math.max(0, to - from);
  const end = fromWallMinutes(start + length);
  return { ...next, endDate: end.date, endTime: form.allDay ? form.endTime : end.time };
}

/** `form` with its start and end moved by whole days and minutes. */
function shifted(form: EventForm, days: number, minutes: number): EventForm {
  const first = parseDayKey(form.startDate);
  const last = parseDayKey(form.endDate);
  if (form.allDay) {
    return {
      ...form,
      startDate: first ? dayKey(addDays(first, days)) : form.startDate,
      endDate: last ? dayKey(addDays(last, days)) : form.endDate,
    };
  }
  const start = formDate(form.startDate, form.startTime);
  const end = formDate(form.endDate, form.endTime);
  if (!start || !end) return form;
  const move = (date: Date) =>
    new Date(
      date.getFullYear(),
      date.getMonth(),
      date.getDate() + days,
      date.getHours(),
      date.getMinutes() + minutes,
    );
  const [from, to] = [move(start), move(end)];
  return {
    ...form,
    startDate: dayKey(from),
    startTime: timeKey(from),
    endDate: dayKey(to),
    endTime: timeKey(to),
  };
}

const minuteOfDay = (date: Date) => date.getHours() * 60 + date.getMinutes();

/** The form of `event` moved to start at `start`, keeping its length. With
 *  scope `all` the series moves by the same distance as the occurrence. */
export function movedForm(event: PlacedEvent, start: Date, scope: Scope = "this"): EventForm {
  const days = dayNumber(start) - dayNumber(event.start);
  const minutes = event.allDay ? 0 : minuteOfDay(start) - minuteOfDay(event.start);
  return shifted(formFromEvent(event, scope), days, minutes);
}
