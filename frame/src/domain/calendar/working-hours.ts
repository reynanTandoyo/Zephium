import { preferences } from "$domain/preferences";

/** The working time of a day in minutes from midnight: `from` is inclusive, `to` exclusive. */
export type WorkingMinutes = { from: number; to: number };

/** ISO weekdays: 1 is Monday and 7 is Sunday, as the core stores them. */
const DEFAULT_DAYS = [1, 2, 3, 4, 5];
const DEFAULT_FROM = 9 * 60;
const DEFAULT_TO = 17 * 60;
const CLOCK = /^([01]\d|2[0-3]):([0-5]\d)$/;

/** The working days as ISO weekdays. A value that is not a list of distinct
 *  digits 1 to 7 falls back to Monday to Friday. */
function workDays(): Set<number> {
  const days = preferences
    .value("calendar.work_days")
    .split(",")
    .map((part) => (/^[1-7]$/.test(part) ? Number(part) : NaN));
  if (days.some(Number.isNaN) || new Set(days).size !== days.length) {
    return new Set(DEFAULT_DAYS);
  }
  return new Set(days);
}

function clock(value: string): number | null {
  const match = CLOCK.exec(value);
  return match ? Number(match[1]) * 60 + Number(match[2]) : null;
}

/** The start and end of work. A start that is not a valid HH:MM, an end that
 *  is not one, or an end that is not later than the start falls back to 09:00-17:00. */
function workRange(): WorkingMinutes {
  const from = clock(preferences.value("calendar.work_start"));
  const to = clock(preferences.value("calendar.work_end"));
  if (from === null || to === null || from >= to) {
    return { from: DEFAULT_FROM, to: DEFAULT_TO };
  }
  return { from, to };
}

/** Whether the day is a working day in the Calendar settings. Sunday is day 7. */
export function isWorkingDay(day: Date): boolean {
  const weekday = day.getDay() === 0 ? 7 : day.getDay();
  return workDays().has(weekday);
}

/** The working minutes of a day, or null when the day is not a working day. */
export function workingMinutes(day: Date): WorkingMinutes | null {
  return isWorkingDay(day) ? workRange() : null;
}
