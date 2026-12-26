import type { ResourceGroupKind, ResourceGroupView } from "$shared/ipc/bindings";

const UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** Making a formatter costs far more than using one, and every sample needs dozens. */
const made = new Map<string, Intl.NumberFormat>();
function numbers(digits: number, locale?: string): Intl.NumberFormat {
  const key = `${locale ?? ""}:${digits}`;
  let number = made.get(key);
  if (!number) {
    number = new Intl.NumberFormat(locale, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });
    made.set(key, number);
  }
  return number;
}

/** A size the way a task manager shows it: whole KB and MB, one decimal from GB. */
export function formatBytes(bytes: number | null, locale?: string): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes < 0) return "—";
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit >= 3 ? 1 : 0;
  return `${numbers(digits, locale).format(value)} ${UNITS[unit]}`;
}

/** A share of the machine: one decimal under 10, whole numbers above, a dash when unread. */
export function formatPercent(value: number | null, locale?: string): string {
  if (value === null || !Number.isFinite(value)) return "—";
  const digits = value < 10 ? 1 : 0;
  return `${numbers(digits, locale).format(Math.max(0, value))} %`;
}

const FIXED: ResourceGroupKind[] = ["app", "interface", "browser", "gpu", "utility", "background"];

/**
 * The rows in a fixed order that never depends on the numbers, so nothing
 * jumps every second: Zephium, the window's own views, the engine, graphics,
 * utilities and background pages, then one row per tab in the order of the
 * tab list, and tabs the list does not know last, by title and then id.
 */
export function ordered(groups: ResourceGroupView[], tabOrder: string[]): ResourceGroupView[] {
  const rank = new Map(tabOrder.map((id, at) => [id, at]));
  const fixed = FIXED.flatMap((kind) => groups.filter((group) => group.kind === kind));
  const known = groups
    .filter((group) => group.kind === "tab" && rank.has(group.tab_id ?? ""))
    .sort((a, b) => rank.get(a.tab_id ?? "")! - rank.get(b.tab_id ?? "")!);
  const unknown = groups
    .filter((group) => group.kind === "tab" && !rank.has(group.tab_id ?? ""))
    .sort(
      (a, b) =>
        (a.title ?? "").localeCompare(b.title ?? "") ||
        (a.tab_id ?? "").localeCompare(b.tab_id ?? ""),
    );
  return [...fixed, ...known, ...unknown];
}

/**
 * Sorts resource groups by memory use descending, with a deterministic
 * tie-breaker so equal rows never shuffle between samples.
 */
export function byMemory(groups: ResourceGroupView[]): ResourceGroupView[] {
  return [...groups].sort(
    (a, b) =>
      (b.usage.memory_bytes ?? 0) - (a.usage.memory_bytes ?? 0) ||
      a.kind.localeCompare(b.kind) ||
      (a.title ?? "").localeCompare(b.title ?? "") ||
      (a.tab_id ?? "").localeCompare(b.tab_id ?? ""),
  );
}
