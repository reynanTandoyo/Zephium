/**
 * Fork-owned (T-746): what the filter panel beside the Mail search bar
 * narrows a search to. Words for the sender, recipients, subject and body,
 * a date range and "has attachments" become the search operators Rust
 * understands (`from:`, `to:`, `subject:`, `body:`, `after:`, `before:`,
 * `has:attachment`); unread and flagged narrow the rows that come back.
 */
import type { MailThread } from "./thread";

/** Where a search looks: the open folder, the open account, or everywhere. */
export type MailSearchScope = "folder" | "account" | "all";

export type MailSearchFilter = {
  from: string;
  to: string;
  subject: string;
  body: string;
  /** Day keys (`YYYY-MM-DD`) or empty; the range includes both days. */
  after: string;
  before: string;
  attachments: boolean;
  unread: boolean;
  flagged: boolean;
};

export const emptySearchFilter = (): MailSearchFilter => ({
  from: "",
  to: "",
  subject: "",
  body: "",
  after: "",
  before: "",
  attachments: false,
  unread: false,
  flagged: false,
});

const DAY = /^\d{4}-\d{2}-\d{2}$/u;
/** Characters one filter word keeps, as the Rust parser does. */
const MAX_WORD_CHARS = 64;

/** `key:value`, quoted when the value has spaces; quotes in it are dropped. */
function operator(key: string, value: string): string | null {
  const clean = value
    .replace(/["\p{Cc}]/gu, "")
    .trim()
    .slice(0, MAX_WORD_CHARS);
  if (!clean) return null;
  return /\s/u.test(clean) ? `${key}:"${clean}"` : `${key}:${clean}`;
}

/** The day after a day key: `before:` is exclusive, the range is not. */
function nextDay(key: string): string {
  const [year, month, day] = key.split("-").map(Number);
  const next = new Date(year!, month! - 1, day! + 1);
  return `${String(next.getFullYear()).padStart(4, "0")}-${String(next.getMonth() + 1).padStart(2, "0")}-${String(next.getDate()).padStart(2, "0")}`;
}

/** The operators the filter adds to a typed search, in a fixed order. */
export function filterQuery(filter: MailSearchFilter): string {
  const words = [
    operator("from", filter.from),
    operator("to", filter.to),
    operator("subject", filter.subject),
    operator("body", filter.body),
    filter.attachments ? "has:attachment" : null,
    DAY.test(filter.after) ? `after:${filter.after}` : null,
    DAY.test(filter.before) ? `before:${nextDay(filter.before)}` : null,
  ];
  return words.filter((word): word is string => word !== null).join(" ");
}

/** The typed search and the filter's operators as one query. */
export function combinedQuery(typed: string, filter: MailSearchFilter): string {
  return [typed.trim(), filterQuery(filter)].filter(Boolean).join(" ");
}

/** How many parts of the filter are set (the date range counts once). */
export function activeFilters(filter: MailSearchFilter): number {
  return (
    [filter.from, filter.to, filter.subject, filter.body].filter((value) => value.trim()).length +
    (filter.after || filter.before ? 1 : 0) +
    [filter.attachments, filter.unread, filter.flagged].filter(Boolean).length
  );
}

/** True when the conversation is one the filter's unread and flagged
 *  choices keep. */
export function keepsThread(
  filter: MailSearchFilter,
  thread: Pick<MailThread, "unread" | "flagged">,
): boolean {
  if (filter.unread && thread.unread === 0) return false;
  if (filter.flagged && !thread.flagged) return false;
  return true;
}
