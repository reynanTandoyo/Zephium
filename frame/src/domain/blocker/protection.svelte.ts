import { commands, type ProtectionSummaryView } from "$shared/ipc/bindings";

export const EMPTY_PROTECTION_SUMMARY: ProtectionSummaryView = {
  site: null,
  page_counts: { total: 0, ads: 0, trackers: 0, scripts: 0, elements: 0 },
  total_counts: { total: 0, ads: 0, trackers: 0, scripts: 0, elements: 0 },
  page_items: [],
  recent_items: [],
  paused: false,
};

let current = $state<ProtectionSummaryView>(EMPTY_PROTECTION_SUMMARY);
let loading = $state(false);
let failed = $state(false);
let generation = 0;

export function snapshot(): ProtectionSummaryView {
  return current;
}

export function isLoading(): boolean {
  return loading;
}

export function hasFailed(): boolean {
  return failed;
}

export function reset(): void {
  generation += 1;
  current = EMPTY_PROTECTION_SUMMARY;
  loading = false;
  failed = false;
}

export async function refresh(site: string | null = null): Promise<ProtectionSummaryView> {
  const token = ++generation;
  loading = true;
  failed = false;
  try {
    const next = await commands.blockerProtectionSummary(site);
    if (token === generation) {
      current = next;
    }
    return next;
  } catch {
    if (token === generation) {
      failed = true;
    }
    return current;
  } finally {
    if (token === generation) {
      loading = false;
    }
  }
}
