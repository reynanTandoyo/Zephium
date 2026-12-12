// Fork-owned (T-777): a server search's hits, shown folder by folder.
import type { MailRow } from "./thread";

const rowDate = (row: MailRow) => row.message.date ?? 0;
const byNewest = (a: MailRow, b: MailRow) =>
  rowDate(b) - rowDate(a) || b.message.uid - a.message.uid;

/**
 * Adds one folder's server hits to the rows already shown, without moving any
 * of them (DEC-022): a hit already shown (a saved hit, or the same message
 * from an earlier answer) takes its row's place with the server's fresher
 * copy, and new hits go after every shown row, newest first. No row is
 * removed while the search runs, so nothing shifts under the reader.
 */
export function mergeHits(rows: readonly MailRow[], hits: readonly MailRow[]): MailRow[] {
  const at = new Map(rows.map((row, index) => [row.key, index]));
  const next = [...rows];
  const added = new Map<string, MailRow>();
  for (const hit of hits) {
    const index = at.get(hit.key);
    if (index === undefined) added.set(hit.key, hit);
    else next[index] = hit;
  }
  return [...next, ...[...added.values()].toSorted(byNewest)];
}

/** How far a server search has come: folders answered of all it reads (T-777). */
export type SearchProgress = { done: number; total: number };
