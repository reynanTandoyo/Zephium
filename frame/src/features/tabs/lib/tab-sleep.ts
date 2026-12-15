import type { SplitGroupView, TabView } from "$shared/ipc/bindings";

/**
 * Fork (T-983): the tabs on screen. The tab in front, or every member of its
 * split pane when that pane is shown. Empty when no tab is in front.
 */
export function shownTabIds(activeId: string | null, split: SplitGroupView | null): string[] {
  if (activeId === null) return [];
  if (split?.members.includes(activeId)) return [...split.members];
  return [activeId];
}

/** Fork (T-983): whether a tab may be offered 'Put tab to sleep'. Only availability: the shell checks again. */
export function canPutToSleep(
  tab: TabView | undefined,
  scope: { activeId: string | null; shownIds: readonly string[]; keepAlive: boolean },
): boolean {
  if (!tab) return false;
  if (tab.id === scope.activeId) return false;
  if (scope.shownIds.includes(tab.id)) return false;
  if ((tab.content ?? "web") !== "web" || !tab.url) return false;
  if (tab.loading) return false;
  if (tab.availability != null) return false;
  if (tab.audio != null) return false;
  if (tab.capture != null) return false;
  if (scope.keepAlive) return false;
  return true;
}
