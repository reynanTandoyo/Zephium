export type PdfPaperMode = "light" | "dark";

const STORAGE_KEY = "zephium.pdf.paper.v1";
const MAX_ENTRIES = 64;

const memoryStore = new Map<string, PdfPaperMode>();

function readPersisted(): Record<string, PdfPaperMode> {
  try {
    const raw = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object") return {};
    const out: Record<string, PdfPaperMode> = {};
    for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (v === "light" || v === "dark") out[k] = v;
    }
    return out;
  } catch {
    return {};
  }
}

function writePersisted(map: Record<string, PdfPaperMode>): void {
  try {
    const keys = Object.keys(map);
    if (keys.length > MAX_ENTRIES) {
      for (const drop of keys.slice(0, keys.length - MAX_ENTRIES)) {
        delete map[drop];
      }
    }
    globalThis.localStorage?.setItem(STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Ignore storage quota or sandbox errors.
  }
}

export function getPdfPaperMode(pdfKey: string, isPrivate = false): PdfPaperMode {
  const mem = memoryStore.get(pdfKey);
  if (mem) return mem;
  if (isPrivate) return "light";
  const persisted = readPersisted();
  return persisted[pdfKey] ?? "light";
}

export function setPdfPaperMode(
  pdfKey: string,
  mode: PdfPaperMode,
  isPrivate = false,
): PdfPaperMode {
  memoryStore.set(pdfKey, mode);
  if (!isPrivate) {
    const persisted = readPersisted();
    persisted[pdfKey] = mode;
    writePersisted(persisted);
  }
  return mode;
}

export function togglePdfPaperMode(pdfKey: string, isPrivate = false): PdfPaperMode {
  const next: PdfPaperMode = getPdfPaperMode(pdfKey, isPrivate) === "light" ? "dark" : "light";
  return setPdfPaperMode(pdfKey, next, isPrivate);
}

/** CSS filter scoped strictly to the PDF canvas (never mutates browser theme). */
export function pdfCanvasPaperFilter(mode: PdfPaperMode): string {
  return mode === "dark" ? "invert(0.92) hue-rotate(180deg)" : "none";
}

export function clearMemoryPaperModes(): void {
  memoryStore.clear();
}
