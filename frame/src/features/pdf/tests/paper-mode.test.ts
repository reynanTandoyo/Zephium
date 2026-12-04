import { beforeEach, describe, expect, it } from "vitest";
import { clearMemoryPaperModes } from "../lib/paper-mode";
import {
  getPdfPaperMode,
  pdfCanvasPaperFilter,
  setPdfPaperMode,
  togglePdfPaperMode,
} from "../index";

describe("pdf/paper-mode", () => {
  beforeEach(() => {
    clearMemoryPaperModes();
    const store = new Map<string, string>();
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => {
          store.set(k, v);
        },
        clear: () => store.clear(),
      },
    });
  });

  it("remembers paper mode per PDF without mutating browser theme", () => {
    expect(getPdfPaperMode("doc-a")).toBe("light");
    expect(togglePdfPaperMode("doc-a")).toBe("dark");
    expect(getPdfPaperMode("doc-a")).toBe("dark");
    expect(getPdfPaperMode("doc-b")).toBe("light");
    expect(pdfCanvasPaperFilter("dark")).toContain("invert");
    expect(pdfCanvasPaperFilter("light")).toBe("none");

    clearMemoryPaperModes();
    expect(getPdfPaperMode("doc-a")).toBe("dark");
  });

  it("never persists paper mode for private tabs", () => {
    setPdfPaperMode("private-doc", "dark", true);
    expect(getPdfPaperMode("private-doc", true)).toBe("dark");
    clearMemoryPaperModes();
    expect(getPdfPaperMode("private-doc", true)).toBe("light");
  });
});
