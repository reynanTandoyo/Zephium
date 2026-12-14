import { remembered } from "$domain/remembered";

/** Remembered across restarts in the native `ui.remembered` setting (T-936). */
const STORAGE_KEY = "zephium.calendar.last.v1";
const MAX_ACCOUNTS = 32;

export interface CalendarAccountLike {
  readonly id: string;
  readonly name: string;
  readonly username?: string | null;
}

export interface CalendarLike {
  readonly id: string;
  readonly account_id: string;
  readonly name: string;
  readonly color?: string | null;
  readonly read_only: boolean;
}

interface CalendarChoiceItem {
  readonly id: string;
  readonly name: string;
  readonly color: string | null;
}

export interface CalendarChoiceGroup {
  readonly account: {
    readonly id: string;
    readonly label: string;
  };
  readonly calendars: readonly CalendarChoiceItem[];
}

interface PersistedLast {
  lastAccount: string | null;
  byAccount: Record<string, string>;
}

function readPersisted(): PersistedLast {
  try {
    const raw = remembered.get(STORAGE_KEY);
    if (!raw) return { lastAccount: null, byAccount: {} };
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return { lastAccount: null, byAccount: {} };
    }
    const obj = parsed as Record<string, unknown>;
    const lastAccount =
      typeof obj.lastAccount === "string" && obj.lastAccount.length > 0 ? obj.lastAccount : null;
    const byAccount: Record<string, string> = {};
    const rawMap = obj.byAccount;
    if (rawMap && typeof rawMap === "object" && !Array.isArray(rawMap)) {
      let count = 0;
      for (const [key, value] of Object.entries(rawMap as Record<string, unknown>)) {
        if (key.length > 0 && typeof value === "string" && value.length > 0) {
          byAccount[key] = value;
          count++;
          if (count >= MAX_ACCOUNTS) break;
        }
      }
    }
    return { lastAccount, byAccount };
  } catch {
    return { lastAccount: null, byAccount: {} };
  }
}

function writePersisted(data: PersistedLast): void {
  const entries = Object.entries(data.byAccount);
  const trimmed =
    entries.length > MAX_ACCOUNTS
      ? Object.fromEntries(entries.slice(entries.length - MAX_ACCOUNTS))
      : data.byAccount;
  remembered.set(
    STORAGE_KEY,
    JSON.stringify({ lastAccount: data.lastAccount, byAccount: trimmed }),
  );
}

export function calendarGroups(
  accounts: readonly CalendarAccountLike[],
  calendars: readonly CalendarLike[],
): CalendarChoiceGroup[] {
  const byAccount = new Map<string, CalendarChoiceItem[]>();
  for (const cal of calendars) {
    if (cal.read_only) continue;
    let list = byAccount.get(cal.account_id);
    if (!list) {
      list = [];
      byAccount.set(cal.account_id, list);
    }
    list.push({
      id: cal.id,
      name: cal.name,
      color: cal.color ?? null,
    });
  }

  const groups: CalendarChoiceGroup[] = [];
  for (const account of accounts) {
    const items = byAccount.get(account.id);
    if (!items || items.length === 0) continue;
    const trimmedUsername = account.username?.trim();
    const label = trimmedUsername && trimmedUsername.length > 0 ? trimmedUsername : account.name;
    groups.push({
      account: { id: account.id, label },
      calendars: items,
    });
  }
  return groups;
}

export function rememberCalendar(accountId: string, calendarId: string): void {
  if (!accountId || !calendarId) return;
  const current = readPersisted();
  const nextMap: Record<string, string> = {};
  for (const [k, v] of Object.entries(current.byAccount)) {
    if (k !== accountId) nextMap[k] = v;
  }
  nextMap[accountId] = calendarId;
  writePersisted({ lastAccount: accountId, byAccount: nextMap });
}

export function lastCalendarOf(accountId: string): string | null {
  if (!accountId) return null;
  const current = readPersisted();
  return current.byAccount[accountId] ?? null;
}

export function lastAccount(): string | null {
  return readPersisted().lastAccount;
}

export function defaultCalendarId(groups: readonly CalendarChoiceGroup[]): string | null {
  if (groups.length === 0) return null;
  const persisted = readPersisted();
  if (persisted.lastAccount) {
    const rememberedCalId = persisted.byAccount[persisted.lastAccount];
    if (rememberedCalId) {
      const group = groups.find((g) => g.account.id === persisted.lastAccount);
      if (group?.calendars.some((c) => c.id === rememberedCalId)) {
        return rememberedCalId;
      }
    }
  }
  return groups[0]?.calendars[0]?.id ?? null;
}
