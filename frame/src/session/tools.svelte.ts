import { surface as browser } from "$domain/surface";
import { setPanelExtent } from "./sidebar-mode.svelte";
import { events } from "$shared/ipc/native-events";
export type ToolKind =
  | "notes"
  | "tasks"
  | "ai"
  | "time"
  | "resources"
  | "history"
  | "downloads"
  | "bookmarks"
  | "reading_list";
/** Fork (T-957): a pinned site shown natively in the tool column is a tool of its own kind. */
export type ActiveTool = ToolKind | "web";
let tool = $state<ActiveTool | null>(null);
/** The assistant's conversation breathes wider than a list. */
const extentOf = (kind: ActiveTool) => (kind === "ai" ? 372 : 336);
/** A tool drawn as a sheet over a mode page (Ask also over Settings), not in the tool column (T-298, T-741). */
let over = $state(false);
let queued = $state<ToolKind | null>(null);
/** Bumped by anything that decides the tool anew, so a landing still in flight is dropped. */
let landing = 0;
let stop: (() => void) | null = null;
let generation = 0;
let initialized = false;
let initializing: Promise<void> | null = null;
export const activeTool = () => tool;
export const overPage = () => over;
/**
 * The tool waiting for the page to close before it opens (docked from its full
 * page, or asked for from a page that gives way to Browse). Ask's full page
 * reads it to hand its chat over to the panel instead of closing it (T-793).
 */
export const queuedTool = () => queued;
// Mail, Calendar, Work and Settings have no tool column: Ask lies over them.
const asksOver = (page: ReturnType<typeof browser.currentPage>) =>
  page === "settings" || browser.isModePage(page);
/**
 * Every other tool lies over a mode page too, so opening it never leaves Mail,
 * Calendar or Work (DEC-074). Work's own Tasks panel stays how Tasks opens there.
 */
const liesOver = (kind: ActiveTool, page: ReturnType<typeof browser.currentPage>) =>
  kind === "ai"
    ? asksOver(page)
    : browser.isModePage(page) && !(page === "work" && kind === "tasks");
/**
 * An open sheet follows the page it is on: over a mode (Ask also over Settings) it
 * is a sheet and the page is never moved aside; anywhere else it is the column panel.
 */
export function followPage(onSheetPage: boolean) {
  if (tool === null || over === onSheetPage) return;
  // A pinned site is a native page: it cannot lie over a mode page as a sheet.
  if (tool === "web" && onSheetPage) {
    close();
    return;
  }
  over = onSheetPage;
  setPanelExtent(onSheetPage ? 0 : extentOf(tool));
}
/** Puts a tool where `page` asks for it: a sheet over a mode, else the column panel. */
function place(kind: ActiveTool, page: ReturnType<typeof browser.currentPage>) {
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
/**
 * Opens the column for a pinned site. A native page cannot lie over a mode
 * page or Settings as a sheet, so it opens only beside Browse; `false` says
 * it did not.
 */
export function openWeb(): boolean {
  landing++;
  if (browser.currentPage() !== null) return false;
  place("web", null);
  return true;
}
export function open(kind: ToolKind) {
  landing++;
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
  landing++;
  queued = kind;
  void browser.close();
}
export function close() {
  landing++;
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
      [
        "notes",
        "tasks",
        "ai",
        "time",
        "resources",
        "history",
        "downloads",
        "bookmarks",
        "reading_list",
      ].includes(kind)
    ) {
      // A tool's own shortcut closes it again.
      if (tool === kind && (browser.currentPage() === null || over)) close();
      else open(kind as ToolKind);
    }
    if (
      queued &&
      ["browser.return", "browser.mail", "browser.calendar", "browser.work"].includes(payload)
    ) {
      // Docked from a full page (or asked for from a page that gave way to Browse): the tool
      // returns to the view now shown, as a sheet over a mode, as Work's own panel or as the
      // column panel in Browse. It lands only once this announcement has reached every
      // listener: this one runs before the surface's (BrowserApp starts it first), and the
      // surface's flushSync runs pending effects before it records the page, so a tool placed
      // here at once is seen by the sidebar on the page being left, turned into a column panel
      // and then closed as a panel left in a mode (T-762).
      const next = queued;
      const page =
        payload === "browser.return" ? null : (payload.slice(8) as "mail" | "calendar" | "work");
      queued = null;
      const attempt = ++landing;
      queueMicrotask(() => {
        if (owner !== generation || attempt !== landing) return;
        place(next, page);
      });
    }
    if (payload === "browser.return-failed") {
      landing++;
      queued = null;
    }
    if (
      [
        "browser.settings",
        "browser.history",
        "browser.downloads",
        "browser.tasks",
        "browser.notes",
        "browser.time",
        "browser.resources",
        "browser.ask",
      ].includes(payload)
    ) {
      // Ask over a mode stays when another page is asked for from there, unless
      // that page is Ask itself in full (T-793); any other tool gives way to the
      // page it was opened in full for.
      if (!over || tool !== "ai" || payload === "browser.ask") {
        tool = null;
        setPanelExtent(0);
      }
      landing++;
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
  landing++;
  initialized = false;
  initializing = null;
  queued = null;
  stop?.();
  stop = null;
  tool = null;
  over = false;
}
