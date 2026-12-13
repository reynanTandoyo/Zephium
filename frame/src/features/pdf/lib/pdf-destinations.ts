// Fork (T-812): where an outline entry or an in-document link leads. A
// destination is a name or an explicit array whose first entry is a page
// reference (or, in malformed files, a page index).

export type DestinationSource = {
  getDestination(id: string): Promise<unknown[] | null>;
  getPageIndex(ref: { num: number; gen: number }): Promise<number>;
  numPages: number;
};

function isRef(value: unknown): value is { num: number; gen: number } {
  return (
    typeof value === "object" &&
    value !== null &&
    Number.isInteger((value as { num?: unknown }).num) &&
    Number.isInteger((value as { gen?: unknown }).gen)
  );
}

/** The 0-based page a destination leads to, or null when it leads nowhere
 *  in this document. */
export async function resolveDestination(
  doc: DestinationSource,
  dest: unknown,
): Promise<number | null> {
  try {
    let explicit: unknown = dest;
    if (typeof dest === "string") {
      if (dest.length > 1024) return null;
      explicit = await doc.getDestination(dest);
    }
    if (!Array.isArray(explicit) || explicit.length === 0) return null;
    const target = explicit[0];
    let index: number | null = null;
    if (isRef(target)) index = await doc.getPageIndex(target);
    else if (Number.isInteger(target)) index = target as number;
    if (index === null || !Number.isInteger(index)) return null;
    return index >= 0 && index < doc.numPages ? index : null;
  } catch {
    return null;
  }
}
