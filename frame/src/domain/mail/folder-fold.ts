/**
 * Which Mail accounts are folded away in the folder list and which accounts
 * show their labels group open. Remembered across restarts in the native
 * `ui.remembered` setting (T-936), one key per list so each stays small.
 * Missing or broken values mean nothing is folded; neither list ever holds
 * more than a bounded number of account ids.
 */
import { remembered } from "$domain/remembered";

export const FOLDER_FOLD_KEY = "zephium.mail.folders.v1";
export const FOLDER_LABELS_KEY = "zephium.mail.labels.v1";
export const FOLDER_FOLD_MAX = 64;

function ids(raw: string | null): string[] {
  if (!raw) return [];
  try {
    const value: unknown = JSON.parse(raw);
    if (!Array.isArray(value) || !value.every((id) => typeof id === "string")) return [];
    return (value as string[]).slice(-FOLDER_FOLD_MAX);
  } catch {
    return [];
  }
}

/** Flips `id` in `list`; an added id beyond the bound drops the oldest one. */
function flip(key: string, id: string) {
  const list = ids(remembered.get(key));
  const next = list.includes(id) ? list.filter((entry) => entry !== id) : [...list, id];
  remembered.set(key, JSON.stringify(next.slice(-FOLDER_FOLD_MAX)));
}

export class FolderFold {
  get collapsed(): ReadonlySet<string> {
    return new Set(ids(remembered.get(FOLDER_FOLD_KEY)));
  }

  get labelsOpen(): ReadonlySet<string> {
    return new Set(ids(remembered.get(FOLDER_LABELS_KEY)));
  }

  isCollapsed(id: string): boolean {
    return ids(remembered.get(FOLDER_FOLD_KEY)).includes(id);
  }

  toggleAccount(id: string): void {
    flip(FOLDER_FOLD_KEY, id);
  }

  isLabelsOpen(id: string): boolean {
    return ids(remembered.get(FOLDER_LABELS_KEY)).includes(id);
  }

  toggleLabels(id: string): void {
    flip(FOLDER_LABELS_KEY, id);
  }
}

/** The one fold state of this window, shared by every folder list. */
export const folderFold = new FolderFold();
