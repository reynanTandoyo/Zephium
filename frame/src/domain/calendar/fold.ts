import { SvelteSet } from "svelte/reactivity";

const STORAGE_KEY = "zephium.calendar.accounts.v1";
const MAX_IDS = 64;

function readPersisted(): string[] {
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (!raw) return [];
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

function writePersisted(ids: Iterable<string>): void {
  try {
    const list = Array.from(ids).slice(0, MAX_IDS);
    globalThis.localStorage?.setItem(STORAGE_KEY, JSON.stringify(list));
  } catch {
    // Ignore storage quota or sandbox errors.
  }
}

export class CalendarFold {
  readonly collapsed = new SvelteSet<string>();

  constructor() {
    for (const id of readPersisted()) {
      this.collapsed.add(id);
    }
  }

  isCollapsed(id: string): boolean {
    return this.collapsed.has(id);
  }

  toggle(id: string): void {
    if (this.collapsed.has(id)) {
      this.collapsed.delete(id);
    } else {
      if (this.collapsed.size >= MAX_IDS) {
        const oldest = this.collapsed.values().next().value;
        if (oldest !== undefined) {
          this.collapsed.delete(oldest);
        }
      }
      this.collapsed.add(id);
    }
    writePersisted(this.collapsed);
  }
}

export const calendarFold = new CalendarFold();
