import { surface as browser } from "$domain/surface";
import { setPanelExtent } from "./sidebar-mode.svelte";
import { events } from "$shared/ipc/native-events";
export type ToolKind = "notes" | "tasks" | "ai" | "time" | "history" | "downloads" | "bookmarks";
let tool = $state<ToolKind | null>(null);
/** The assistant's conversation breathes wider than a list. */
const extentOf = (kind: ToolKind) => (kind === "ai" ? 372 : 336);
/** A tool drawn as a sheet over a mode page (Ask also over Settings), not in the tool column (T-298, T-741). */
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
 * Every other tool lies over a mode page too, so opening it never leaves Mail,
 * Calendar or Work (DEC-074). Work's own Tasks panel stays how Tasks opens there.
 */
const liesOver = (kind: ToolKind, page: ReturnType<typeof browser.currentPage>) =>
  kind === "ai"
    ? asksOver(page)
    : browser.isModePage(page) && !(page === "work" && kind === "tasks");
/**
 * An open sheet follows the page it is on: over a mode (Ask also over Settings) it
 * is a sheet and the page is never moved aside; anywhere else it is the column panel.
 */
export function followPage(onSheetPage: boolean) {
  if (tool === null || over === onSheetPage) return;
  over = onSheetPage;
  setPanelExtent(onSheetPage ? 0 : extentOf(tool));
}
/** Puts a tool where `page` asks for it: a sheet over a mode, else the column panel. */
function place(kind: ToolKind, page: ReturnType<typeof browser.currentPage>) {
  if (liesOver(kind, page)) {
    queued = null;
    tool = kind;
    over = true;
    setPanelExtent(0);
    return;
  }
  // The column widens at once; native slides the page aside to make room.
  tool = kind;
  over = false;
  setPanelExtent(extentOf(kind));
}
export function open(kind: ToolKind) {
  // A tool opens beside the view it is asked from; a page that cannot hold it gives way to Browse.
  const page = browser.currentPage();
  if (!liesOver(kind, page) && page !== null && page !== "work") {
    queued = kind;
    void browser.open(null);
    return;
  }
  place(kind, page);
}
/**
 * A tool open as a full page goes back to being a panel: the page closes to the view
 * it was opened over (Browse, Mail, Calendar or Work) and the tool opens there once
 * that view is shown (T-742, DEC-075).
 */
export function dock(kind: ToolKind) {
  queued = kind;
  void browser.close();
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
    if (queued && ["browser.mail", "browser.calendar", "browser.work"].includes(payload)) {
      // Docked from a full page opened over a mode: the tool returns there, as a sheet or
      // as Work's own panel. The page is not read back, so this does not depend on listener order.
      const next = queued;
      queued = null;
      place(next, payload.slice(8) as "mail" | "calendar" | "work");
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
      // Ask over a mode stays when another page is asked for from there; any other
      // tool gives way to the page it was opened in full for.
      if (!over || tool !== "ai") {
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
