import type { TabView } from "$shared/ipc/bindings";

/**
 * Whether the tab list draws a tab asleep: its page was let go, or (DEC-080)
 * it is frozen like Edge's sleeping tabs with its page kept. The tab in front
 * is never asleep, whatever else is said of it.
 */
export function tabAsleep(tab: TabView, active: boolean): boolean {
  const state = tab.availability?.state;
  return !active && (state === "sleeping" || state === "frozen");
}
