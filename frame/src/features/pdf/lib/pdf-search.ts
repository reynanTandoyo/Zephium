// Fork (T-814): finding text in a PDF. Pages are searched as pdf.js reports
// their text: a list of pieces, some ending a line. A match is named by the
// piece and offset where it starts and ends, which is how the text layer
// draws it.

export type TextPiece = { str: string; hasEOL?: boolean };
type TextPosition = { item: number; offset: number };
/** `end` is exclusive: the offset just after the last matched character. */
export type PageMatch = { start: TextPosition; end: TextPosition };
export type MatchRef = { page: number; index: number };

/** Most matches counted on one page; a query that common is not useful. */
export const MAX_PAGE_MATCHES = 1000;
/** Longest query searched for. */
export const MAX_QUERY_LENGTH = 256;

function fold(char: string): string {
  const lower = char.toLowerCase();
  return lower.length === char.length ? lower : char;
}

/** Every place `query` occurs on a page, ignoring case. A line break between
 *  pieces reads as a space. */
export function findInPage(items: readonly TextPiece[], query: string): PageMatch[] {
  const needle = Array.from(query.slice(0, MAX_QUERY_LENGTH).trim(), fold)
    .join("")
    .replace(/\s+/gu, " ");
  if (!needle) return [];
  let text = "";
  const where: (TextPosition | null)[] = [];
  items.forEach((piece, item) => {
    for (let offset = 0; offset < piece.str.length; offset += 1) {
      text += fold(piece.str[offset]!);
      where.push({ item, offset });
    }
    if (piece.hasEOL && !/\s$/u.test(text)) {
      text += " ";
      where.push(null);
    }
  });
  text = text.replace(/\s/gu, " ");
  const matches: PageMatch[] = [];
  let from = 0;
  while (matches.length < MAX_PAGE_MATCHES) {
    const at = text.indexOf(needle, from);
    if (at < 0) break;
    from = at + needle.length;
    const first = where.slice(at, at + needle.length).find((spot) => spot !== null);
    const last = where
      .slice(at, at + needle.length)
      .reverse()
      .find((spot) => spot !== null);
    if (!first || !last) continue;
    matches.push({ start: first, end: { item: last.item, offset: last.offset + 1 } });
  }
  return matches;
}

/** The 1-based ordinal of a match among all pages, by their counts. */
export function matchOrdinal(counts: readonly number[], at: MatchRef): number {
  let before = 0;
  for (let page = 0; page < at.page && page < counts.length; page += 1) before += counts[page]!;
  return before + at.index + 1;
}

/** The match after (or before) `at`, wrapping around the document; the first
 *  (or last) one when there is no current match. `null` when none exists. */
export function stepMatch(
  counts: readonly number[],
  at: MatchRef | null,
  forward: boolean,
  from = 0,
): MatchRef | null {
  const pages = counts.length;
  if (!counts.some((count) => count > 0)) return null;
  if (at && at.page < pages) {
    const next = at.index + (forward ? 1 : -1);
    if (next >= 0 && next < counts[at.page]!) return { page: at.page, index: next };
  }
  const start = at ? at.page : Math.min(Math.max(from, 0), pages - 1) - (forward ? 1 : -1);
  for (let step = 1; step <= pages; step += 1) {
    const page = (((start + (forward ? step : -step)) % pages) + pages) % pages;
    const count = counts[page]!;
    if (count > 0) return { page, index: forward ? 0 : count - 1 };
  }
  return null;
}
