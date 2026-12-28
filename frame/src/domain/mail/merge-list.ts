/** What each draft was read as, by draft key. Bookkeeping only: nothing renders it. */
export function originsOf<V extends object>(
  drafts: readonly (V & { key: number })[],
): Map<number, V> {
  return new Map(drafts.map(({ key, ...value }): [number, V] => [key, value as unknown as V]));
}

/**
 * Brings a list read again into a draft the person may have changed.
 * `origins` holds, by draft key, the entry each draft was read as (also for
 * drafts the person removed). Without changes of their own the draft becomes
 * the new list. Otherwise their edits, additions and removals stay, untouched
 * entries follow the new list, and entries new to it are put in.
 */
export function mergeList<V extends object>(
  drafts: readonly (V & { key: number })[],
  origins: Map<number, V>,
  theirs: readonly V[],
  id: (value: V) => string,
  same: (a: V, b: V) => boolean,
  nextKey: () => number,
): (V & { key: number })[] {
  const left: (V | null)[] = [...theirs];
  const take = (wanted: string) => {
    const at = left.findIndex((value) => value !== null && id(value) === wanted);
    if (at < 0) return null;
    const found = left[at]!;
    left[at] = null;
    return found;
  };
  const clean =
    drafts.length === origins.size &&
    drafts.every((draft) => {
      const origin = origins.get(draft.key);
      return origin !== undefined && same(draft, origin);
    });
  const next = new Map<number, V>();
  const result: (V & { key: number })[] = [];
  for (const draft of drafts) {
    const origin = origins.get(draft.key);
    const found = take(id(origin ?? draft));
    if (found) next.set(draft.key, found);
    if (origin && same(draft, origin)) {
      // Spacing the person is typing is not a difference, so it is kept.
      if (found) result.push(same(found, draft) ? draft : { ...found, key: draft.key });
    } else result.push(draft);
  }
  // Removed by the person and still stored: stays removed.
  for (const [key, origin] of origins) {
    if (drafts.some((draft) => draft.key === key)) continue;
    const found = take(id(origin));
    if (found) next.set(key, found);
  }
  left.forEach((value, at) => {
    if (value === null) return;
    const key = nextKey();
    next.set(key, value);
    result.splice(Math.min(at, result.length), 0, { ...value, key });
  });
  if (clean) {
    // Also follow a new order.
    const order = [...next.entries()];
    const keys = theirs.map((value) => order.find(([, known]) => known === value)![0]);
    result.sort((a, b) => keys.indexOf(a.key) - keys.indexOf(b.key));
  }
  origins.clear();
  for (const [key, value] of next) origins.set(key, value);
  return result;
}
