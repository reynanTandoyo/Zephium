import { remembered } from "$domain/remembered";

/** Remembered across restarts in the native `ui.remembered` setting (T-936). */
const STORAGE_KEY = "zephium.calendar.accounts.v1";
const MAX_IDS = 64;

function readPersisted(): string[] {
  const raw = remembered.get(STORAGE_KEY);
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const ids: string[] = [];
    for (const item of parsed) {
      if (typeof item === "string" && item.length > 0) {
        ids.push(item);
        if (ids.length >= MAX_IDS) break;
      }
    }
    return ids;
  } catch {
    return [];
  }
}

export class CalendarFold {
  get collapsed(): ReadonlySet<string> {
    return new Set(readPersisted());
  }

  isCollapsed(id: string): boolean {
    return readPersisted().includes(id);
  }

  toggle(id: string): void {
    const ids = readPersisted();
    const next = ids.includes(id)
      ? ids.filter((entry) => entry !== id)
      : [...ids.slice(-(MAX_IDS - 1)), id];
    remembered.set(STORAGE_KEY, JSON.stringify(next));
  }
}

export const calendarFold = new CalendarFold();
