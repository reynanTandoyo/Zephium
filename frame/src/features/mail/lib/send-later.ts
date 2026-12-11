/**
 * The usual Send later times (T-706): in an hour, tomorrow morning and next
 * Monday morning, in the person's own time zone. A choice that would fall
 * within the next ten minutes is left out.
 */
import * as m from "$shared/i18n/messages";
import { dateLocale, formatClock, formatDayMonth } from "$domain/time";

/** Morning, the hour the "morning" choices send at. */
const MORNING = 8;

export type LaterChoice = { id: string; label: string; when: string; at: Date };

// In the chosen date and time formats (T-738), such as `Mon 14.12. 08:00`.
const timeOnly = (at: Date) => formatClock(at);
const dayAndTime = (at: Date) =>
  `${new Intl.DateTimeFormat(dateLocale(), { weekday: "short" }).format(at)} ${formatDayMonth(at)} ${formatClock(at)}`;

function morningAfter(now: Date, days: number): Date {
  const at = new Date(now);
  at.setDate(at.getDate() + days);
  at.setHours(MORNING, 0, 0, 0);
  return at;
}

/**
 * `soon` is the first choice: in an hour (Send later) or later today, three
 * hours ahead (Snooze, T-711).
 */
export function laterChoices(now: Date, soon: "hour" | "today" = "hour"): LaterChoice[] {
  const hour = new Date(now.getTime() + (soon === "hour" ? 1 : 3) * 60 * 60 * 1000);
  hour.setSeconds(0, 0);
  const tomorrow = morningAfter(now, 1);
  // Next Monday, never today: on a Monday it is a week ahead.
  const monday = morningAfter(now, (8 - now.getDay()) % 7 || 7);
  const choices: LaterChoice[] = [
    {
      id: "hour",
      label: soon === "hour" ? m.mail_send_later_hour() : m.mail_snooze_later_today(),
      when: timeOnly(hour),
      at: hour,
    },
    {
      id: "tomorrow",
      label: m.mail_send_later_tomorrow(),
      when: dayAndTime(tomorrow),
      at: tomorrow,
    },
  ];
  // Tomorrow already is Monday on a Sunday: one choice is enough.
  if (monday.getTime() !== tomorrow.getTime()) {
    choices.push({
      id: "monday",
      label: m.mail_send_later_monday(),
      when: dayAndTime(monday),
      at: monday,
    });
  }
  return choices.filter(
    (choice) =>
      choice.at.getTime() - now.getTime() >= 10 * 60 * 1000 &&
      // "Later today" is only offered while three hours ahead is still today.
      !(choice.id === "hour" && soon === "today" && choice.at.getDate() !== now.getDate()),
  );
}

/** A date as the value a `datetime-local` field takes, in local time. */
export function localInputValue(at: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}T${pad(at.getHours())}:${pad(at.getMinutes())}`;
}
