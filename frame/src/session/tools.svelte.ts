import { surface as browser } from "$domain/surface";
import { setPanelExtent } from "./sidebar-mode.svelte";
import { events } from "$shared/ipc/native-events";
export type ToolKind = "notes" | "tasks" | "ai" | "time" | "history" | "downloads" | "bookmarks";
let tool = $state<ToolKind | null>(null);
/** The assistant's conversation breathes wider than a list. */
const extentOf = (kind: ToolKind) => (kind === "ai" ? 372 : 336);
/** Ask drawn as a sheet over a mode or Settings page, not in the tool column (T-298). */
let over = $state(false);
let queued: ToolKind | null = null;
let stop: (() => void) | null = null;
let generation = 0;
let initialized = false;
let initializing: Promise<void> | null = null;
export const activeTool = () => tool;
export const overPage = () => over;
// Mail, Calendar, Work and Settings have no tool column: Ask lies over them.
const asksOver = (page: ReturnType<typeof browser.currentPage>) =>
  page === "settings" || browser.isModePage(page);
/**
 * Ask follows the page it is on: over a mode or Settings it is a sheet and the
 * page is never moved aside; anywhere else it is the column panel again.
 */
export function followPage(onSheetPage: boolean) {
  if (tool !== "ai" || over === onSheetPage) return;
  over = onSheetPage;
  setPanelExtent(onSheetPage ? 0 : extentOf("ai"));
}
export function open(kind: ToolKind) {
  // Work keeps the column, so a tool opens beside its canvas; any other page gives way to Browse.
  const page = browser.currentPage();
  if (kind === "ai" && asksOver(page)) {
    queued = null;
    tool = kind;
    over = true;
    setPanelExtent(0);
    return;
  }
  if (page !== null && page !== "work") {
    queued = kind;
    void browser.open(null);
    return;
  }
  // The column widens at once; native slides the page aside to make room.
  tool = kind;
  over = false;
  setPanelExtent(extentOf(kind));
}
export function close() {
  queued = null;
  tool = null;
  over = false;
  setPanelExtent(0);
}
async function initialize(owner: number) {
  const unsubscribe = await events.uiCommand.listen(({ payload }) => {
    if (owner !== generation) return;
    const kind = payload.slice(5);
    if (
      payload.startsWith("tool.") &&
      ["notes", "tasks", "ai", "time", "history", "downloads", "bookmarks"].includes(kind)
    ) {
      // A tool's own shortcut closes it again.
      if (tool === kind && (browser.currentPage() === null || over)) close();
      else open(kind as ToolKind);
    }
    if (payload === "browser.return" && queued) {
      const next = queued;
      queued = null;
      open(next);
    }
    if (payload === "browser.return-failed") queued = null;
    if (
      [
        "browser.settings",
        "browser.history",
        "browser.downloads",
        "browser.tasks",
        "browser.notes",
        "browser.time",
      ].includes(payload)
    ) {
      // Ask over a mode stays when another page is asked for from there.
      if (!over) {
        tool = null;
        setPanelExtent(0);
      }
      queued = null;
    }
  });
  if (owner !== generation) unsubscribe();
  else {
    stop = unsubscribe;
    initialized = true;
  }
}

export function init(): Promise<void> {
  if (initializing) return initializing;
  if (initialized) return Promise.resolve();
  const task = initialize(++generation);
  initializing = task;
  void task.then(
    () => {
      if (initializing === task) initializing = null;
    },
    () => {
      if (initializing === task) initializing = null;
    },
  );
  return task;
}
export function dispose() {
  generation++;
  initialized = false;
  initializing = null;
  queued = null;
  stop?.();
  stop = null;
  tool = null;
  over = false;
}
