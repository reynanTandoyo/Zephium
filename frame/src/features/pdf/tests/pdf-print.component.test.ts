import { afterEach, describe, expect, it, vi } from "vitest";
import { MAX_PRINT_PIXELS, printPdf, printScale } from "../lib/pdf-print";

vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({});
});

const PIXEL =
  "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

afterEach(() => {
  document.querySelector("[data-pdf-print]")?.remove();
  window.dispatchEvent(new Event("afterprint"));
});

describe("printing a PDF (T-812)", () => {
  it("draws pages at print resolution, but never past the pixel cap", () => {
    expect(printScale(612, 792)).toBeCloseTo(150 / 72);
    const huge = printScale(14_400, 14_400);
    expect(14_400 * huge * 14_400 * huge).toBeLessThanOrEqual(MAX_PRINT_PIXELS * 1.0001);
    expect(printScale(0, 0)).toBe(1);
  });

  it("puts one picture per page on paper and takes them away after", async () => {
    const print = vi.fn(() => true);
    const shown = await printPdf(document, 2, async () => PIXEL, undefined, print);
    expect(shown).toBe(true);
    expect(print).toHaveBeenCalledOnce();
    expect(document.querySelectorAll("[data-pdf-print] img")).toHaveLength(2);
    expect(document.querySelector("[data-pdf-print-page]")?.textContent).toContain("margin: 0");
    window.dispatchEvent(new Event("afterprint"));
    expect(document.querySelector("[data-pdf-print]")).toBeNull();
    expect(document.querySelector("[data-pdf-print-page]")).toBeNull();
    expect(document.documentElement.dataset.pdfPrinting).toBeUndefined();
  });

  it("cleans up when no dialog opened, a page failed or the reader closed", async () => {
    expect(
      await printPdf(
        document,
        1,
        async () => PIXEL,
        undefined,
        () => false,
      ),
    ).toBe(false);
    expect(document.querySelector("[data-pdf-print]")).toBeNull();
    expect(document.documentElement.dataset.pdfPrinting).toBeUndefined();

    const print = vi.fn(() => true);
    const failing = async () => Promise.reject(new Error("bad page"));
    expect(await printPdf(document, 1, failing, undefined, print)).toBe(false);
    expect(
      await printPdf(
        document,
        3,
        async () => PIXEL,
        () => true,
        print,
      ),
    ).toBe(false);
    expect(print).not.toHaveBeenCalled();
    expect(document.querySelector("[data-pdf-print]")).toBeNull();
  });
});
