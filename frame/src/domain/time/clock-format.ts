import { preferences } from "$domain/preferences";
import { getLocale } from "$shared/i18n/runtime";
import { firstDayOfWeek } from "./time-model";

/** How times of day are written: the locale's own way, or always 12 or 24 hour. */
export type TimeFormat = "system" | "12h" | "24h";

/** How dates are written in numbers (T-738): day.month.year (the default),
 *  month/day/year, year-month-day, or the locale's own way. */
export type DateFormat = "system" | "dmy" | "mdy" | "ymd";

/** The chosen time format; anything unknown counts as "system". Read inside
 *  an effect or a derived value, it follows the setting. */
export function timeFormat(): TimeFormat {
  const value = preferences.value("ui.time-format");
  return value === "12h" || value === "24h" ? value : "system";
}

/** The chosen date format; anything unknown counts as "system". */
export function dateFormat(): DateFormat {
  const value = preferences.value("ui.date-format");
  return value === "dmy" || value === "mdy" || value === "ymd" ? value : "system";
}

/** The part of `Intl.DateTimeFormat` options that applies the time format.
 *  A 24-hour clock counts 0-23, as `hour12: false` would not in every engine. */
export function timeOptions(format: TimeFormat = timeFormat()): Intl.DateTimeFormatOptions {
  if (format === "12h") return { hour12: true };
  if (format === "24h") return { hourCycle: "h23" };
  return {};
}

const MAX_FORMATTERS = 64;
const formatters = new Map<string, Intl.DateTimeFormat>();

function formatter(locale: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const key = `${locale}|${JSON.stringify(options)}`;
  let found = formatters.get(key);
  if (!found) {
    if (formatters.size >= MAX_FORMATTERS) formatters.clear();
    found = new Intl.DateTimeFormat(locale, options);
    formatters.set(key, found);
  }
  return found;
}

/** A time of day such as `09:30`, `09:30 AM` or `9:30` in the interface
 *  language and the chosen format. `extra` adds fields, such as a weekday. */
export function formatClock(date: Date, extra: Intl.DateTimeFormatOptions = {}): string {
  return formatter(getLocale(), {
    hour: "2-digit",
    minute: "2-digit",
    ...extra,
    ...timeOptions(),
  }).format(date);
}

/** The label of an hour row in a time grid: `4 AM` for 12-hour, `04:00` for
 *  24-hour, and the locale's own short form (`4 AM`, `04 Uhr`) for system. */
export function formatHour(hour: number): string {
  const at = new Date(2026, 0, 1, hour);
  const format = timeFormat();
  const options: Intl.DateTimeFormatOptions =
    format === "24h"
      ? { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }
      : format === "12h"
        ? { hour: "numeric", hour12: true }
        : { hour: "numeric" };
  return formatter(getLocale(), options).format(at);
}

/** The locale for dates written with words (`9 December 2026`): English puts
 *  the day first when the date format does and the month first when it does;
 *  other languages keep their own order. */
export function dateLocale(format: DateFormat = dateFormat()): string {
  const locale = getLocale();
  if (!/^en(?:-|$)/iu.test(locale)) return locale;
  if (format === "dmy") return "en-GB";
  if (format === "mdy") return "en-US";
  return locale;
}

const pad = (value: number, width = 2) => String(value).padStart(width, "0");

/** The order of day, month and year in `format`; for "system" the locale's. */
function dateOrder(format: DateFormat): ("day" | "month" | "year")[] {
  if (format === "dmy") return ["day", "month", "year"];
  if (format === "mdy") return ["month", "day", "year"];
  if (format === "ymd") return ["year", "month", "day"];
  const order = formatter(getLocale(), { year: "numeric", month: "2-digit", day: "2-digit" })
    .formatToParts(new Date(2026, 11, 31))
    .map((part) => part.type)
    .filter((type): type is "day" | "month" | "year" => ["day", "month", "year"].includes(type));
  return order.length === 3 ? order : ["day", "month", "year"];
}

/** A date in numbers: `31.12.2026`, `12/31/2026`, `2026-12-31` or the
 *  locale's own numeric form. */
export function formatDate(date: Date, format: DateFormat = dateFormat()): string {
  const day = pad(date.getDate());
  const month = pad(date.getMonth() + 1);
  const year = pad(date.getFullYear(), 4);
  if (format === "dmy") return `${day}.${month}.${year}`;
  if (format === "mdy") return `${month}/${day}/${year}`;
  if (format === "ymd") return `${year}-${month}-${day}`;
  return formatter(getLocale(), { year: "numeric", month: "2-digit", day: "2-digit" }).format(date);
}

/** A day and month without the year: `31.12.`, `12/31` or `12-31`. */
export function formatDayMonth(date: Date, format: DateFormat = dateFormat()): string {
  const day = pad(date.getDate());
  const month = pad(date.getMonth() + 1);
  if (format === "dmy") return `${day}.${month}.`;
  if (format === "mdy") return `${month}/${day}`;
  if (format === "ymd") return `${month}-${day}`;
  return formatter(getLocale(), { month: "2-digit", day: "2-digit" }).format(date);
}

/** A date and time of day: `09.12.2026 21:36` by default. */
export function formatDateTime(date: Date): string {
  return `${formatDate(date)} ${formatClock(date)}`;
}

/** What an empty date field shows: `DD.MM.YYYY`, `MM/DD/YYYY` or `YYYY-MM-DD`. */
export function datePattern(format: DateFormat = dateFormat()): string {
  if (format === "dmy") return "DD.MM.YYYY";
  if (format === "mdy") return "MM/DD/YYYY";
  if (format === "ymd") return "YYYY-MM-DD";
  const names = { day: "DD", month: "MM", year: "YYYY" };
  return dateOrder(format)
    .map((part) => names[part])
    .join("/");
}

/** A day key (`YYYY-MM-DD`) written in the chosen format; empty for no day. */
export function formatDayKey(key: string, format: DateFormat = dateFormat()): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/u.exec(key);
  if (!match) return "";
  return formatDate(new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3])), format);
}

/** The day key (`YYYY-MM-DD`) of a date typed in the chosen format, in any
 *  separator; a year-first date is read as such in every format. Two-digit
 *  years are in this century. `null` when it is not a real day. */
export function parseDateText(text: string, format: DateFormat = dateFormat()): string | null {
  const parts = text
    .trim()
    .split(/[^0-9]+/u)
    .filter(Boolean);
  if (parts.length !== 3 || parts.some((part) => part.length > 4)) return null;
  const order: ("day" | "month" | "year")[] =
    parts[0]!.length === 4 ? ["year", "month", "day"] : dateOrder(format);
  const value = { day: 0, month: 0, year: 0 };
  order.forEach((name, index) => (value[name] = Number(parts[index])));
  if (parts[order.indexOf("year")]!.length <= 2) value.year += 2000;
  if (value.year < 1 || value.year > 9999) return null;
  const date = new Date(value.year, value.month - 1, value.day);
  if (
    date.getFullYear() !== value.year ||
    date.getMonth() !== value.month - 1 ||
    date.getDate() !== value.day
  )
    return null;
  return `${pad(value.year, 4)}-${pad(value.month)}-${pad(value.day)}`;
}

/** A time value (`HH:MM`, 24-hour) written in the chosen time format; empty
 *  for no time. */
export function formatTimeValue(value: string, format: TimeFormat = timeFormat()): string {
  const match = /^(\d{2}):(\d{2})$/u.exec(value);
  if (!match) return "";
  const at = new Date(2026, 0, 1, Number(match[1]), Number(match[2]));
  return formatter(getLocale(), {
    hour: "2-digit",
    minute: "2-digit",
    ...timeOptions(format),
  }).format(at);
}

/** The `HH:MM` value of a typed time of day: `9`, `930`, `9:30`, `9.30`,
 *  `21:30`, `9:30 pm`. `null` when it is not a time of day. */
export function parseTimeValue(text: string): string | null {
  const trimmed = text.trim().toLowerCase();
  const match = /^(\d{1,2})(?:[:.h ]?(\d{2}))?\s*(a\.?m?\.?|p\.?m?\.?)?$/u.exec(trimmed);
  if (!match) return null;
  let hour = Number(match[1]);
  const minute = match[2] === undefined ? 0 : Number(match[2]);
  const half = match[3]?.[0];
  if (half) {
    if (hour < 1 || hour > 12) return null;
    hour = (hour % 12) + (half === "p" ? 12 : 0);
  }
  if (hour > 23 || minute > 59) return null;
  return `${pad(hour)}:${pad(minute)}`;
}

/** What a date field needs to follow the settings (T-738): how it writes and
 *  reads a day, what it shows empty, the week's first day and the language
 *  of month names. Read in a template, it follows the settings. */
export function dateFieldProps() {
  const format = dateFormat();
  return {
    format: (key: string) => formatDayKey(key, format),
    parse: (text: string) => parseDateText(text, format),
    placeholder: datePattern(format),
    firstDay: firstWeekday(),
    locale: dateLocale(format),
  };
}

/** What a time field needs to follow the time format setting (T-738). */
export function timeFieldProps() {
  const format = timeFormat();
  return {
    format: (value: string) => formatTimeValue(value, format),
    parse: parseTimeValue,
    placeholder: format === "12h" ? "hh:mm AM" : "HH:MM",
  };
}

/** The hour row label of the instant `at` in another IANA `zone` (T-722): the
 *  same form as {@link formatHour}, with minutes when the zone is off by part
 *  of an hour (`3:30 PM`, `15:30`). Empty for a zone the engine does not know. */
export function formatZoneHour(at: Date, zone: string): string {
  try {
    const minute = Number(formatter("en-US", { minute: "numeric", timeZone: zone }).format(at));
    const format = timeFormat();
    const options: Intl.DateTimeFormatOptions =
      format === "24h"
        ? { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }
        : format === "12h"
          ? { hour: "numeric", hour12: true }
          : { hour: "numeric" };
    if (minute !== 0) options.minute = "2-digit";
    return formatter(getLocale(), { ...options, timeZone: zone }).format(at);
  } catch {
    return "";
  }
}

/** The short name of `zone` at `at`, such as `EST` or `GMT+5:30`; the id
 *  itself when the engine has none. */
export function zoneShortName(zone: string, at: Date): string {
  try {
    const parts = formatter(getLocale(), { timeZone: zone, timeZoneName: "short" }).formatToParts(
      at,
    );
    return parts.find((part) => part.type === "timeZoneName")?.value ?? zone;
  } catch {
    return zone;
  }
}

/** The first day of the week, counted from Sunday as 0: Sunday (0), Monday
 *  (1) or Saturday (6) when chosen, otherwise the locale's own first day. */
export function firstWeekday(): number {
  const value = preferences.value("ui.week-start");
  if (value === "sunday") return 0;
  if (value === "monday") return 1;
  if (value === "saturday") return 6;
  return firstDayOfWeek() % 7;
}
