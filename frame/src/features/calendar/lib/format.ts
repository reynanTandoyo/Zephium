import * as m from "$shared/i18n/messages";
import type { CalendarFault, CalendarView, PlacedEvent } from "$domain/calendar";
import { addDays, dayNumber } from "$domain/calendar";
import { dateLocale, formatHour, timeOptions } from "$domain/time";

export { inkFor, safeColor } from "$domain/calendar";

/** Dates with words follow the date format's order (T-738): `9 December`
 *  rather than `December 9` in English when the day comes first. */
const formatter = (options: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat(dateLocale(), options);

/** `Sat`, `Sam.`, `土`: the weekday in the interface language. */
export const weekdayShort = (date: Date) => formatter({ weekday: "short" }).format(date);
export const dayOfMonth = (date: Date) => formatter({ day: "numeric" }).format(date);
export const monthTitle = (date: Date) =>
  formatter({ month: "long", year: "numeric" }).format(date);
export const dayTitle = (date: Date) =>
  formatter({ weekday: "long", day: "numeric", month: "long", year: "numeric" }).format(date);
export const dayHeading = (date: Date) =>
  formatter({ weekday: "long", day: "numeric", month: "long" }).format(date);
/** A time of day in the chosen time format (Settings > General). */
export const timeLabel = (date: Date) =>
  formatter({ hour: "numeric", minute: "2-digit", ...timeOptions() }).format(date);

/** The hour label of a grid row, such as `9 AM` or `09:00`. */
export const hourLabel = (hour: number) => formatHour(hour);

/** The title above a view: the month, the day, or the span of days. */
export function viewTitle(view: CalendarView, days: readonly Date[], anchor: Date): string {
  return viewTitles(view, days, anchor)[0]!;
}

/**
 * The same title from its full form down to its shortest (T-761): the toolbar shows the
 * longest that fits, so a narrow toolbar reads `7 – 13 Dec` instead of `7 – 13 Dec 2…`.
 * Each form is whole; none is cut.
 */
export function viewTitles(view: CalendarView, days: readonly Date[], anchor: Date): string[] {
  const forms = (() => {
    if (view === "month")
      return [monthTitle(anchor), formatter({ month: "short", year: "numeric" }).format(anchor)];
    if (view === "year") return [formatter({ year: "numeric" }).format(anchor)];
    if (view === "day") {
      const day = days[0]!;
      return [
        dayTitle(day),
        formatter({ weekday: "short", day: "numeric", month: "short", year: "numeric" }).format(
          day,
        ),
        formatter({ day: "numeric", month: "short", year: "numeric" }).format(day),
        formatter({ day: "numeric", month: "short" }).format(day),
      ];
    }
    const first = days[0]!;
    const last = days[days.length - 1]!;
    return [
      formatter({ day: "numeric", month: "short", year: "numeric" }).formatRange(first, last),
      spanWithoutYear(first, last),
    ];
  })();
  return [...new Set(forms)];
}

/**
 * `7 – 13 Dec`, and `28 Dec – 3 Jan` across the turn of a year, where a range without a
 * year still prints both years: each end is then formatted alone and joined by the
 * locale's own range separator.
 */
function spanWithoutYear(first: Date, last: Date): string {
  const short = formatter({ day: "numeric", month: "short" });
  if (first.getFullYear() === last.getFullYear()) return short.formatRange(first, last);
  const separator =
    short
      .formatRangeToParts(first, last)
      .find((part) => part.source === "shared" && part.type === "literal")?.value ?? " – ";
  return `${short.format(first)}${separator}${short.format(last)}`;
}

/** The time line of an event: all-day, a span of dates, or from–to. */
export function eventWhen(event: Pick<PlacedEvent, "allDay" | "start" | "end">): string {
  if (event.allDay) {
    const last = addDays(event.end, -1);
    return dayNumber(last) > dayNumber(event.start)
      ? formatter({ day: "numeric", month: "short", year: "numeric" }).formatRange(
          event.start,
          last,
        )
      : `${dayTitle(event.start)} · ${m.calendar_all_day()}`;
  }
  const sameDay = dayNumber(event.start) === dayNumber(event.end);
  if (sameDay)
    return `${dayTitle(event.start)} · ${formatter({ hour: "numeric", minute: "2-digit", ...timeOptions() }).formatRange(event.start, event.end)}`;
  return formatter({
    weekday: "short",
    day: "numeric",
    month: "short",
    hour: "numeric",
    minute: "2-digit",
    ...timeOptions(),
  }).formatRange(event.start, event.end);
}

/** The words for an away or focus event; `null` for an ordinary one (T-721). */
export function kindText(kind: string | null | undefined): string | null {
  if (kind === "out_of_office") return m.calendar_kind_out_of_office();
  if (kind === "focus_time") return m.calendar_kind_focus_time();
  return null;
}

/** `title`, led by its kind for an away or focus event (T-721). */
export function titleWithKind(title: string, kind: string | null | undefined): string {
  const text = kindText(kind);
  return text ? m.calendar_kind_labelled({ kind: text, title }) : title;
}

/** A guest's reply in words (T-718). */
export function rsvpText(partstat: string): string {
  if (partstat === "accepted") return m.calendar_rsvp_accepted();
  if (partstat === "declined") return m.calendar_rsvp_declined();
  if (partstat === "tentative") return m.calendar_rsvp_tentative();
  return m.calendar_rsvp_needs_action();
}

const NOT_IN_ADDRESS = /[\s<>()[\]\\,;:"]/u;

/** A plain `local@domain` address, the shape the backend admits. */
export function isGuestAddress(text: string): boolean {
  const at = text.indexOf("@");
  if (at < 1 || at > 64 || text.length > 254 || NOT_IN_ADDRESS.test(text)) return false;
  const domain = text.slice(at + 1);
  return !domain.includes("@") && domain.includes(".") && !/^[.-]|[.-]$/u.test(domain);
}

/** Reminder offsets in the words the editor offers. */
export function reminderLabel(minutes: number): string {
  if (minutes === 0) return m.calendar_reminder_at_start();
  if (minutes % 1440 === 0) return m.calendar_reminder_days({ count: minutes / 1440 });
  if (minutes % 60 === 0) return m.calendar_reminder_hours({ count: minutes / 60 });
  return m.calendar_reminder_minutes({ count: minutes });
}

/** What a failed operation says to the person. */
export function faultText(fault: CalendarFault): string {
  switch (fault) {
    case "network":
    case "timeout":
    case "server":
    case "not_found":
      return m.calendar_fault_network();
    case "unauthorized":
    case "forbidden":
    case "credentials":
      return m.calendar_fault_auth();
    case "conflict":
      return m.calendar_fault_conflict();
    case "insecure":
      return m.calendar_fault_insecure();
    case "invalid_input":
    case "too_large":
    case "limit":
    case "parse":
      return m.calendar_fault_invalid();
    case "read_only":
      return m.calendar_read_only_note();
    case "storage":
      return m.calendar_fault_storage();
    case "unsupported":
      return m.calendar_fault_unsupported();
    case "unavailable":
      return m.calendar_fault_unavailable();
  }
}
