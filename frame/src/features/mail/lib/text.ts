import type { MailFolderV1 } from "$shared/ipc/bindings";
import * as m from "$shared/i18n/messages";
import { dateLocale, formatDate, timeOptions } from "$domain/time";
import type { CalendarFailure } from "$shared/lib/native-call";

// The failure words live with the shared account form (T-234) and are re-exported for Mail.
export { reasonText } from "$features/accounts";

/** A folder's name: its role's own word, else the name the server gave it. */
export function folderLabel(folder: Pick<MailFolderV1, "role" | "name">): string {
  switch (folder.role) {
    case "inbox":
      return m.mail_folder_inbox();
    case "drafts":
      return m.mail_folder_drafts();
    case "sent":
      return m.mail_folder_sent();
    case "archive":
      return m.mail_folder_archive();
    case "junk":
      return m.mail_folder_junk();
    case "trash":
      return m.mail_folder_trash();
    default:
      return folder.name;
  }
}

const sameDay = (a: Date, b: Date) =>
  a.getFullYear() === b.getFullYear() &&
  a.getMonth() === b.getMonth() &&
  a.getDate() === b.getDate();

/** Time today, day and month this year, full date before that. Times follow
 *  the time format in Settings > General: `timeOptions()` sets the hour cycle
 *  on top of the locale's short time style. */
export function formatWhen(seconds: number | null, now = new Date()): string {
  if (seconds === null) return "";
  const date = new Date(seconds * 1000);
  if (sameDay(date, now))
    return new Intl.DateTimeFormat(undefined, { timeStyle: "short", ...timeOptions() }).format(
      date,
    );
  // Day and month in the order the date format puts them (T-738).
  if (date.getFullYear() === now.getFullYear()) {
    return new Intl.DateTimeFormat(dateLocale(), { month: "short", day: "numeric" }).format(date);
  }
  return formatDate(date);
}

export const formatFull = (seconds: number | null) =>
  seconds === null
    ? ""
    : new Intl.DateTimeFormat(dateLocale(), {
        dateStyle: "full",
        timeStyle: "short",
        ...timeOptions(),
      }).format(new Date(seconds * 1000));

/** A message's date and time in its conversation card (T-799): short enough
 *  for one line beside the sender, in the date and time format of Settings. */
export const formatStamp = (seconds: number | null) =>
  seconds === null
    ? ""
    : new Intl.DateTimeFormat(dateLocale(), {
        dateStyle: "medium",
        timeStyle: "short",
        ...timeOptions(),
      }).format(new Date(seconds * 1000));

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

/** A tooltip that names the action and its key. */
export const tip = (label: string, keys: string) => m.mail_tip({ label, keys });

/** Why an invitation answer could not change the calendar, in words (T-748). */
export function calendarFailureText(error: CalendarFailure): string {
  switch (error) {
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
