import { preferences } from "$domain/preferences";
import { getLocale } from "$shared/i18n/runtime";
import { firstDayOfWeek } from "./time-model";

/** How times of day are written: the locale's own way, or always 12 or 24 hour. */
export type TimeFormat = "system" | "12h" | "24h";

/** The chosen time format; anything unknown counts as "system". Read inside
 *  an effect or a derived value, it follows the setting. */
export function timeFormat(): TimeFormat {
  const value = preferences.value("ui.time-format");
  return value === "12h" || value === "24h" ? value : "system";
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
