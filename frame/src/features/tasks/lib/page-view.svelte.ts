import { SvelteMap } from "svelte/reactivity";
import { remembered } from "$domain/remembered";
import type { TaskScope } from "./task-sections";

/** Last chosen task scope, remembered across restarts in `ui.remembered` (T-945). */
export const TASK_SCOPE_KEY = "zephium.tasks.scope.v1";
const VALID_SCOPES: readonly TaskScope[] = ["inbox", "today", "upcoming", "all", "completed"];

export function rememberedTaskScope(): TaskScope {
  const saved = remembered.get(TASK_SCOPE_KEY);
  return saved && (VALID_SCOPES as readonly string[]).includes(saved)
    ? (saved as TaskScope)
    : "today";
}

export function rememberTaskScope(scope: TaskScope): void {
  remembered.set(TASK_SCOPE_KEY, scope);
}

/** Profile-local presentation state, shared by task navigation and the page.
 * Durable task/list membership remains in Rust. */
export type PageView = { scope: TaskScope; trashed: boolean; board: boolean; list: string | null };
const initial = (): PageView => ({
  scope: rememberedTaskScope(),
  trashed: false,
  board: false,
  list: null,
});
const views = new SvelteMap<string, PageView>();
let owner = "unbound";
let view = $state<PageView>(initial());
export const pageView = () => view;
export function setPageProfile(profile: string) {
  if (owner === profile) return;
  views.set(owner, view);
  owner = profile;
  view = views.get(profile) ?? initial();
}
export function setPageView(patch: Partial<PageView>, profile?: string) {
  if (profile) setPageProfile(profile);
  if (patch.scope) rememberTaskScope(patch.scope);
  view = { ...view, ...patch };
}
