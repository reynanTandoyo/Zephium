/**
 * Quick add (T-719): a title typed with its time in plain English, such as
 * "Lunch with Ann tomorrow 1pm" or "Review friday 3-4:30pm". What names a
 * day, a time, a range, a length or "all day" is taken out of the title; what
 * is not said comes from the slot that was clicked.
 *
 * English words only. Text the parser does not understand stays in the title,
 * so nothing typed is lost.
 */

/** The slot the quick add started from, and what the text made of it. */
export type QuickSlot = { start: Date; end: Date; allDay: boolean };
export type QuickResult = QuickSlot & { title: string };

/** Longest text read; a title is at most 1,000 characters anyway. */
const MAX_INPUT = 1_000;

const WEEKDAYS = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
const MONTHS = [
  "january",
  "february",
  "march",
  "april",
  "may",
  "june",
  "july",
  "august",
  "september",
  "october",
  "november",
  "december",
];

// The patterns below admit only real names, so three letters tell them apart.
const weekdayIndex = (word: string): number =>
  WEEKDAYS.findIndex((name) => name.slice(0, 3) === word.slice(0, 3));
const monthIndex = (word: string): number =>
  MONTHS.findIndex((name) => name.slice(0, 3) === word.slice(0, 3));

const WEEKDAY =
  "(sun(?:day)?|mon(?:day)?|tue(?:s(?:day)?)?|wed(?:nesday)?|thu(?:r(?:s(?:day)?)?)?|fri(?:day)?|sat(?:urday)?)";
const MONTH =
  "(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)";
const CLOCK = "(\\d{1,2})(?::(\\d{2}))?\\s*(am|pm|a\\.m\\.|p\\.m\\.)?";

const day = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate());
const plusDays = (date: Date, count: number) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate() + count);
const at = (date: Date, minutes: number) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate(), 0, minutes);
const minutesOf = (date: Date) => date.getHours() * 60 + date.getMinutes();

/** Minutes after midnight for a clock reading; `null` when it is not one.
 *  Without am or pm, an hour from 1 to 7 is read as the afternoon, the way
 *  people say "at 3" for a meeting. */
function clock(
  hours: string,
  minutes: string | undefined,
  meridiem: string | undefined,
): number | null {
  let hour = Number(hours);
  const minute = minutes === undefined ? 0 : Number(minutes);
  if (!Number.isInteger(hour) || minute > 59) return null;
  const half = meridiem?.replace(/\./gu, "");
  if (half) {
    if (hour < 1 || hour > 12) return null;
    hour = (hour % 12) + (half === "pm" ? 12 : 0);
  } else if (hour > 23) {
    return null;
  } else if (hour >= 1 && hour <= 7 && hours.length === 1) {
    hour += 12;
  }
  return hour * 60 + minute;
}

type Found = { from: number; to: number };

/** Reads `text` against the clicked `slot`; `now` decides what "today" and
 *  a weekday mean. */
export function parseQuick(input: string, slot: QuickSlot, now = new Date()): QuickResult {
  const text = input.slice(0, MAX_INPUT);
  const lower = text.toLowerCase();
  const taken: Found[] = [];
  const free = (from: number, to: number) =>
    taken.every((span) => to <= span.from || from >= span.to);
  /** The first match of `pattern` in text not yet taken. */
  const take = (pattern: RegExp): RegExpExecArray | null => {
    const global = new RegExp(pattern.source, "giu");
    for (let match = global.exec(lower); match; match = global.exec(lower)) {
      const from = match.index;
      const to = from + match[0].length;
      if (match[0].length > 0 && free(from, to)) {
        taken.push({ from, to });
        return match;
      }
      if (match[0].length === 0) global.lastIndex++;
    }
    return null;
  };

  const today = day(now);
  let date: Date | null = null;
  let allDay: boolean | null = null;
  let startMinutes: number | null = null;
  let endMinutes: number | null = null;
  let length: number | null = null;
  let evening = false;

  if (take(/\ball[- ]day\b/u)) allDay = true;

  // Days, the most specific words first.
  const match = take(/\b(?:on\s+)?(\d{4})-(\d{2})-(\d{2})\b/u);
  if (match) {
    const parsed = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
    if (parsed.getMonth() === Number(match[2]) - 1) date = parsed;
    else taken.pop();
  }
  if (!date) {
    const monthDay =
      take(new RegExp(`\\b(?:on\\s+)?${MONTH}\\.?\\s+(\\d{1,2})(?:st|nd|rd|th)?\\b`, "u")) ??
      take(
        new RegExp(
          `\\b(?:on\\s+)?(?:the\\s+)?(\\d{1,2})(?:st|nd|rd|th)?\\s+(?:of\\s+)?${MONTH}\\b\\.?`,
          "u",
        ),
      );
    if (monthDay) {
      const first = /^\d/u.test(monthDay[1] ?? "");
      const month = monthIndex((first ? monthDay[2] : monthDay[1])!.replace(/\.$/u, ""));
      const dayOfMonth = Number(first ? monthDay[1] : monthDay[2]);
      const candidate = new Date(today.getFullYear(), month, dayOfMonth);
      if (month >= 0 && candidate.getMonth() === month) {
        // A date already past means next year's.
        date =
          candidate.getTime() < today.getTime()
            ? new Date(today.getFullYear() + 1, month, dayOfMonth)
            : candidate;
      } else {
        taken.pop();
      }
    }
  }
  if (!date && take(/\bday after tomorrow\b/u)) date = plusDays(today, 2);
  if (!date && take(/\b(?:tomorrow|tmrw|tmr)\b/u)) date = plusDays(today, 1);
  if (!date && take(/\btonight\b/u)) {
    date = today;
    evening = true;
  }
  if (!date && take(/\btoday\b/u)) date = today;
  if (!date) {
    const inDays = take(/\bin\s+(\d{1,3})\s+days?\b/u);
    if (inDays) date = plusDays(today, Number(inDays[1]));
  }
  if (!date && take(/\bnext week\b/u)) date = plusDays(today, 7);
  if (!date) {
    const weekday = take(new RegExp(`\\b(?:(next|this|on)\\s+)?${WEEKDAY}\\b`, "u"));
    if (weekday) {
      const target = weekdayIndex(weekday[2]!);
      if (target >= 0) {
        let ahead = (target - today.getDay() + 7) % 7;
        // "next friday" is never today; a bare weekday may be.
        if (weekday[1] === "next" && ahead === 0) ahead = 7;
        date = plusDays(today, ahead);
      }
    }
  }

  // Times: a range, then a single time.
  const range = take(
    new RegExp(
      `\\b(?:from\\s+|at\\s+|@\\s*)?${CLOCK}\\s*(?:-|–|to|until|till)\\s*${CLOCK}(?=\\s|$|[,.;!?])`,
      "u",
    ),
  );
  if (range) {
    const endHalf = range[6];
    let from = clock(range[1]!, range[2], range[3] ?? endHalf);
    const to = clock(range[4]!, range[5], endHalf ?? range[3]);
    // "11-1pm": the start is the morning before an afternoon end.
    if (from !== null && to !== null && !range[3] && endHalf && from >= to) {
      from = clock(range[1]!, range[2], endHalf === "pm" ? "am" : "pm");
    }
    if (
      from !== null &&
      to !== null &&
      (range[3] || endHalf || range[2] || range[5] || /from|at|@/u.test(range[0]))
    ) {
      startMinutes = from;
      endMinutes = to > from ? to : to + 24 * 60;
    } else {
      taken.pop();
    }
  }
  if (startMinutes === null) {
    const named = take(/\b(?:at\s+)?(noon|midday|midnight)\b/u);
    if (named) startMinutes = named[1] === "midnight" ? 0 : 12 * 60;
  }
  if (endMinutes === null) {
    const single =
      take(new RegExp(`(?:\\bat\\s+|@\\s*)${CLOCK}(?=\\s|$|[,.;!?])`, "u")) ??
      take(/\b(\d{1,2})(?::(\d{2}))?\s*(am|pm|a\.m\.|p\.m\.)(?=\s|$|[,.;!?])/u) ??
      take(/\b(\d{1,2}):(\d{2})()(?=\s|$|[,.;!?])/u);
    if (single) {
      const minutes = clock(single[1]!, single[2], single[3] || undefined);
      if (minutes === null) taken.pop();
      else startMinutes = minutes;
    }
  }

  // A length: "for 2h", "for 30 min", "for an hour", "for half an hour".
  const half = take(/\bfor\s+half\s+an?\s+hour\b/u);
  if (half) length = 30;
  if (length === null) {
    const hour = take(/\bfor\s+an?\s+hour\b/u);
    if (hour) length = 60;
  }
  if (length === null) {
    const amount = take(/\bfor\s+(\d+(?:\.\d+)?)\s*(h|hrs?|hours?|m|mins?|minutes?)\b/u);
    if (amount) {
      const count = Number(amount[1]);
      const minutes = Math.round(amount[2]!.startsWith("h") ? count * 60 : count);
      if (minutes > 0 && minutes <= 14 * 24 * 60) length = minutes;
      else taken.pop();
    }
  }

  const title = cut(text, taken);
  const baseDay = day(slot.start);
  const onDay = date ?? baseDay;
  const timed = startMinutes !== null || endMinutes !== null || length !== null || evening;
  if (allDay === true || (slot.allDay && !timed)) {
    const span = Math.max(
      1,
      Math.round((day(slot.end).getTime() - baseDay.getTime()) / 86_400_000),
    );
    return { title, allDay: true, start: onDay, end: plusDays(onDay, date ? 1 : span) };
  }
  const slotLength = slot.allDay
    ? 60
    : Math.max(15, Math.round((slot.end.getTime() - slot.start.getTime()) / 60_000));
  const from = startMinutes ?? (evening ? 19 * 60 : slot.allDay ? 9 * 60 : minutesOf(slot.start));
  const start = at(onDay, from);
  const end =
    endMinutes !== null
      ? at(onDay, endMinutes)
      : new Date(start.getTime() + (length ?? slotLength) * 60_000);
  return { title, allDay: false, start, end };
}

/** `text` without the taken spans, and without words left hanging by them. */
function cut(text: string, taken: readonly Found[]): string {
  const spans = [...taken].sort((a, b) => a.from - b.from);
  let out = "";
  let at = 0;
  for (const span of spans) {
    out += `${text.slice(at, span.from)} `;
    at = span.to;
  }
  out += text.slice(at);
  return out
    .replace(/\s+/gu, " ")
    .replace(/\s+([,.;!?])/gu, "$1")
    .replace(/(?:\s|^)(?:at|on|from|for|by)\s*$/iu, "")
    .replace(/^[\s,;-]+|[\s,;-]+$/gu, "")
    .trim();
}
