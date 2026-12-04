import type { CalendarAccountV1, MailAccountV1, OAuthProviderV1 } from "$shared/ipc/bindings";

/**
 * What an account is. `google` and `microsoft` sign in with the provider and
 * may have both a mailbox and a calendar; `imap` is a mailbox with a password;
 * `caldav` and `feed` are calendars only.
 */
export type EntryKind = "google" | "microsoft" | "imap" | "caldav" | "feed";

/**
 * One line of Settings > Accounts: a person's account at a provider, with the
 * mailbox and the calendar it has (either may be missing).
 */
export type AccountEntry = {
  /** Stable while the entry's accounts stay: the mail id, else the calendar id. */
  key: string;
  kind: EntryKind;
  /** The sign-in provider of a Google or Microsoft entry, else null. */
  provider: OAuthProviderV1 | null;
  /** What to call it. */
  name: string;
  /** The address or user name shown beneath the name; empty for a feed. */
  address: string;
  mail: MailAccountV1 | null;
  calendar: CalendarAccountV1 | null;
};

const same = (a: string | null | undefined, b: string | null | undefined) =>
  typeof a === "string" &&
  typeof b === "string" &&
  a.trim() !== "" &&
  a.trim().toLocaleLowerCase() === b.trim().toLocaleLowerCase();

/** The calendar account that belongs to this mailbox: same provider, same address. */
function partnerOf(
  mail: MailAccountV1,
  calendars: readonly CalendarAccountV1[],
  taken: ReadonlySet<string>,
): CalendarAccountV1 | null {
  const provider = mail.oauth?.provider;
  if (!provider) return null;
  const candidates = calendars.filter(
    (calendar) => !taken.has(calendar.id) && calendar.kind === provider,
  );
  return (
    candidates.find((calendar) => same(calendar.username, mail.email)) ??
    candidates.find((calendar) => same(calendar.name, mail.email)) ??
    null
  );
}

const calendarKind = (calendar: CalendarAccountV1): EntryKind =>
  calendar.kind === "google" || calendar.kind === "microsoft"
    ? calendar.kind
    : calendar.kind === "subscription"
      ? "feed"
      : "caldav";

/**
 * Every mail and calendar account in one list. A Google or Microsoft mailbox
 * and the calendar of the same provider and address are one entry (an account
 * never shows up twice); everything else stands alone: a password mailbox, a
 * CalDAV or feed calendar, a provider calendar with no mailbox beside it.
 * Mailboxes keep their saved order and come first.
 */
export function mergeAccounts(
  mails: readonly MailAccountV1[],
  calendars: readonly CalendarAccountV1[],
): AccountEntry[] {
  const taken = new Set<string>();
  const entries: AccountEntry[] = [];
  for (const mail of mails) {
    const calendar = partnerOf(mail, calendars, taken);
    if (calendar) taken.add(calendar.id);
    const provider = mail.oauth?.provider ?? null;
    entries.push({
      key: mail.id,
      kind: provider ?? "imap",
      provider,
      name: mail.display_name.trim() || mail.email,
      address: mail.email,
      mail,
      calendar,
    });
  }
  for (const calendar of calendars) {
    if (taken.has(calendar.id)) continue;
    const kind = calendarKind(calendar);
    entries.push({
      key: calendar.id,
      kind,
      provider: kind === "google" || kind === "microsoft" ? kind : null,
      name: calendar.name.trim() || calendar.username || calendar.server_url,
      address: kind === "feed" ? "" : (calendar.username ?? ""),
      mail: null,
      calendar,
    });
  }
  return entries;
}

/** Mail can be switched on for this entry: a provider account has a sign-in to reuse. */
export const canAddMail = (entry: AccountEntry) => entry.mail === null && entry.provider !== null;

/** Calendar can be switched on for this entry. A password mailbox cannot: it has no sign-in. */
export const canAddCalendar = (entry: AccountEntry) =>
  entry.calendar === null && entry.provider !== null;
