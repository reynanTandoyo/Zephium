import { commands, type ReaderArticleV1 } from "$shared/ipc/bindings";

export type ReaderFont = "sans" | "serif" | "mono";
export type ReaderSize = "sm" | "md" | "lg" | "xl";
export type ReaderWidth = "narrow" | "medium" | "wide";
export type ReaderTheme = "auto" | "light" | "sepia" | "dark";

export type ReaderPrefs = {
  font: ReaderFont;
  size: ReaderSize;
  width: ReaderWidth;
  theme: ReaderTheme;
};

const PREFS_KEY = "zephium.reader.prefs.v1";

const DEFAULT_PREFS: ReaderPrefs = {
  font: "serif",
  size: "md",
  width: "medium",
  theme: "auto",
};

function loadPrefs(): ReaderPrefs {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (!raw) return { ...DEFAULT_PREFS };
    const parsed = JSON.parse(raw) as Partial<ReaderPrefs>;
    return {
      font:
        parsed.font === "sans" || parsed.font === "serif" || parsed.font === "mono"
          ? parsed.font
          : DEFAULT_PREFS.font,
      size:
        parsed.size === "sm" || parsed.size === "md" || parsed.size === "lg" || parsed.size === "xl"
          ? parsed.size
          : DEFAULT_PREFS.size,
      width:
        parsed.width === "narrow" || parsed.width === "medium" || parsed.width === "wide"
          ? parsed.width
          : DEFAULT_PREFS.width,
      theme:
        parsed.theme === "auto" ||
        parsed.theme === "light" ||
        parsed.theme === "sepia" ||
        parsed.theme === "dark"
          ? parsed.theme
          : DEFAULT_PREFS.theme,
    };
  } catch {
    return { ...DEFAULT_PREFS };
  }
}

function savePrefs(prefs: ReaderPrefs): void {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota or private-mode restrictions.
  }
}

let activeTabId = $state<string | null>(null);
let loading = $state(false);
let article = $state<ReaderArticleV1 | null>(null);
let error = $state<string | null>(null);
let prefs = $state<ReaderPrefs>(loadPrefs());
let requestSeq = 0;
/** What a command asked of the speech, until the reader view has done it. */
let speech = $state<"toggle" | "stop" | null>(null);
/** The document the reader was opened on, learnt from the tab's address. */
let openedDocument: string | null = null;

const documentOf = (url: string | null | undefined) => (url ? (url.split("#")[0] ?? null) : null);

/** Asks Rust to keep the page's native view out of (or back in) the layout. */
function cover(tabId: string, covered: boolean): void {
  void commands.pageReaderCover(tabId, covered).catch(() => {});
}

/**
 * Opens Reader view for `tabId` and extracts its article via the engine's
 * isolated-world reader. Exported for Reading list (T-953) and chrome commands.
 */
export async function openReader(tabId: string | null | undefined): Promise<boolean> {
  if (!tabId) return false;
  const seq = ++requestSeq;
  if (activeTabId !== null && activeTabId !== tabId) cover(activeTabId, false);
  activeTabId = tabId;
  openedDocument = null;
  // Rust lays the page's native view aside so this view is what shows.
  cover(tabId, true);
  loading = true;
  error = null;
  article = null;
  try {
    const extracted = await commands.pageReaderExtract(tabId);
    if (seq !== requestSeq) return false;
    article = extracted;
    loading = false;
    return true;
  } catch {
    if (seq !== requestSeq) return false;
    loading = false;
    error = "extract_failed";
    return false;
  }
}

export function closeReader(): void {
  requestSeq++;
  if (activeTabId !== null) cover(activeTabId, false);
  activeTabId = null;
  openedDocument = null;
  speech = null;
  loading = false;
  article = null;
  error = null;
}

/** The reader's button and command: in, and back to the page (T-1245, DEC-128). */
export function toggleReader(tabId: string | null | undefined): void {
  if (readerState.isOpenFor(tabId)) closeReader();
  else void openReader(tabId);
}

/** The Read aloud command: play or pause, opening the reader first if needed. */
export function requestReadAloud(tabId: string | null | undefined): void {
  if (!tabId) return;
  if (!readerState.isOpenFor(tabId)) void openReader(tabId);
  speech = "toggle";
}

export function requestStopReading(): void {
  if (activeTabId !== null) speech = "stop";
}

export function speechRequestDone(): void {
  speech = null;
}

/**
 * The reader shows the document it was opened on: when its tab goes to
 * another one (a link, Back, the address bar), the reader closes and the page
 * shows again. A fragment or a reload is the same document.
 */
export function followReaderTab(tabId: string | null | undefined, url: string | null | undefined) {
  if (!tabId || tabId !== activeTabId) return;
  const current = documentOf(url);
  if (current === null) return;
  if (openedDocument === null) openedDocument = current;
  else if (current !== openedDocument) closeReader();
}

export function updateReaderPrefs(patch: Partial<ReaderPrefs>): void {
  prefs = { ...prefs, ...patch };
  savePrefs(prefs);
}

/** Heuristic for showing the address-area Reader button on article-like web pages. */
export function looksLikeArticleUrl(url: string | null | undefined): boolean {
  if (!url) return false;
  try {
    const parsed = URL.parse(url);
    if (parsed === null) return false;
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return false;
    const path = parsed.pathname.replace(/\/+$/, "");
    return path.length > 1;
  } catch {
    return false;
  }
}

export const readerState = {
  tabId: (): string | null => activeTabId,
  isOpenFor: (tabId: string | null | undefined): boolean =>
    tabId !== null && tabId !== undefined && activeTabId === tabId,
  loading: (): boolean => loading,
  article: (): ReaderArticleV1 | null => article,
  error: (): string | null => error,
  prefs: (): ReaderPrefs => prefs,
  speech: (): "toggle" | "stop" | null => speech,
};
