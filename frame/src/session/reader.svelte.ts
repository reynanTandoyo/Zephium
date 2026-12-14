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

/**
 * Opens Reader view for `tabId` and extracts its article via the engine's
 * isolated-world reader. Exported for Reading list (T-953) and chrome commands.
 */
export async function openReader(tabId: string | null | undefined): Promise<boolean> {
  if (!tabId) return false;
  const seq = ++requestSeq;
  activeTabId = tabId;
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
  activeTabId = null;
  loading = false;
  article = null;
  error = null;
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
};
