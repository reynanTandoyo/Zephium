/**
 * Which Mail accounts are folded away in the folder list and which accounts
 * show their labels group open. A per-window convenience: it lives in
 * localStorage, survives broken or missing storage and never holds more than
 * a bounded number of account ids per set.
 */
import { SvelteSet } from "svelte/reactivity";

export const FOLDER_FOLD_KEY = "zephium.mail.folders.v1";
export const FOLDER_FOLD_MAX = 64;

type Saved = { collapsed: string[]; labelsOpen: string[] };

function ids(value: unknown): string[] {
  if (!Array.isArray(value) || !value.every((id) => typeof id === "string")) return [];
  return (value as string[]).slice(-FOLDER_FOLD_MAX);
}

function readSaved(): Saved {
  try {
    const raw = globalThis.localStorage?.getItem(FOLDER_FOLD_KEY);
    if (!raw) return { collapsed: [], labelsOpen: [] };
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return { collapsed: [], labelsOpen: [] };
    const record = parsed as Record<string, unknown>;
    return { collapsed: ids(record.collapsed), labelsOpen: ids(record.labelsOpen) };
  } catch {
    return { collapsed: [], labelsOpen: [] };
  }
}

/** Flips `id` in `set`; an added id beyond the bound drops the oldest one. */
function flip(set: SvelteSet<string>, id: string) {
  if (set.delete(id)) return;
  set.add(id);
  for (const oldest of set) {
    if (set.size <= FOLDER_FOLD_MAX) break;
    set.delete(oldest);
  }
}

export class FolderFold {
  readonly collapsed: SvelteSet<string>;
  readonly labelsOpen: SvelteSet<string>;

  constructor() {
    const saved = readSaved();
    this.collapsed = new SvelteSet(saved.collapsed);
    this.labelsOpen = new SvelteSet(saved.labelsOpen);
  }

  isCollapsed(id: string): boolean {
    return this.collapsed.has(id);
  }

  toggleAccount(id: string): void {
    flip(this.collapsed, id);
    this.save();
  }

  isLabelsOpen(id: string): boolean {
    return this.labelsOpen.has(id);
  }

  toggleLabels(id: string): void {
    flip(this.labelsOpen, id);
    this.save();
  }

  private save() {
    const saved: Saved = { collapsed: [...this.collapsed], labelsOpen: [...this.labelsOpen] };
    try {
      globalThis.localStorage?.setItem(FOLDER_FOLD_KEY, JSON.stringify(saved));
    } catch {
      // Storage can be missing, full or blocked: the state stays in memory.
    }
  }
}

/** The one fold state of this window, shared by every folder list. */
export const folderFold = new FolderFold();
