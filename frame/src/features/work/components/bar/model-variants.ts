import { entryLabel } from "$domain/ai";
import type { WorkModelEntry, WorkModelReasoning } from "$shared/ipc/bindings";

const ORDER: readonly WorkModelReasoning[] = ["low", "medium", "high", "xhigh", "max"];
const SUFFIX_TO_LEVEL: Record<string, WorkModelReasoning> = {
  low: "low",
  medium: "medium",
  med: "medium",
  high: "high",
  xhigh: "xhigh",
  max: "max",
};

export type ModelOption = {
  id: string;
  label: string;
  entry: WorkModelEntry;
  variants: Partial<Record<WorkModelReasoning, WorkModelEntry>> | null;
  levels: readonly WorkModelReasoning[];
  activeLevel: WorkModelReasoning | null;
};

/** Extracts `{ base, level }` from labels like `"Gemini 4 Neon (High)"`. */
function parseVariantLabel(label: string): { base: string; level: WorkModelReasoning } | null {
  const match = /^(?<base>.+?)\s+\((?<tag>low|medium|med|high|xhigh|max)\)$/iu.exec(label.trim());
  if (!match?.groups) return null;
  const level = SUFFIX_TO_LEVEL[match.groups.tag!.toLowerCase()];
  const base = match.groups.base?.trim();
  if (!level || !base) return null;
  return { base, level };
}

/**
 * Collapses provider entries whose labels differ only by a trailing thinking-level
 * tag (such as Antigravity's `Gemini 4 Neon (High)` / `(Low)`) into one model option.
 */
export function groupModelOptions(
  entries: readonly WorkModelEntry[],
  chosenId: string | null,
): ModelOption[] {
  type Bucket = {
    base: string;
    variants: Partial<Record<WorkModelReasoning, WorkModelEntry>>;
    entries: WorkModelEntry[];
  };
  const buckets = new Map<string, Bucket>();
  const order: Array<{ kind: "single"; entry: WorkModelEntry } | { kind: "bucket"; key: string }> =
    [];

  for (const entry of entries) {
    const parsed = parseVariantLabel(entryLabel(entry));
    if (!parsed) {
      order.push({ kind: "single", entry });
      continue;
    }
    const key = `${entry.model.provider}:${parsed.base.toLowerCase()}`;
    let bucket = buckets.get(key);
    if (!bucket) {
      bucket = { base: parsed.base, variants: {}, entries: [] };
      buckets.set(key, bucket);
      order.push({ kind: "bucket", key });
    }
    if (!bucket.variants[parsed.level]) {
      bucket.variants[parsed.level] = entry;
      bucket.entries.push(entry);
    }
  }

  return order.map((item) => {
    if (item.kind === "single") {
      return {
        id: item.entry.id,
        label: entryLabel(item.entry),
        entry: item.entry,
        variants: null,
        levels: [],
        activeLevel: null,
      };
    }
    const bucket = buckets.get(item.key)!;
    const levels = ORDER.filter((level) => Boolean(bucket.variants[level]));
    if (levels.length <= 1) {
      const only = bucket.entries[0]!;
      return {
        id: only.id,
        label: entryLabel(only),
        entry: only,
        variants: null,
        levels: [],
        activeLevel: null,
      };
    }
    const activeLevel = levels.find((level) => bucket.variants[level]?.id === chosenId) ?? null;
    const preferredLevel =
      activeLevel ??
      (["medium", "high", "low", "xhigh", "max"] as const).find((l) => bucket.variants[l]) ??
      levels[0]!;
    const representative = bucket.variants[preferredLevel]!;
    return {
      id: representative.id,
      label: bucket.base,
      entry: representative,
      variants: bucket.variants,
      levels,
      activeLevel,
    };
  });
}

/** The level a model runs `wanted` at: the closest it takes, the stronger on a tie (as Rust). */
export function nearestEffort(
  levels: readonly WorkModelReasoning[],
  wanted: WorkModelReasoning,
): WorkModelReasoning | null {
  const rank = ORDER.indexOf(wanted);
  let best: WorkModelReasoning | null = null;
  for (const level of levels) {
    const gap = Math.abs(ORDER.indexOf(level) - rank);
    if (best === null || gap <= Math.abs(ORDER.indexOf(best) - rank)) best = level;
  }
  return best;
}
