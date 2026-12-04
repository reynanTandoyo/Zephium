import { describe, expect, it, vi } from "vitest";
import { PDFDocument } from "pdf-lib";
import { commands } from "$shared/ipc/bindings";
import {
  addFreehandStroke,
  addHighlight,
  addSignatureText,
  addTextNote,
  closePdfDocument,
  compressPdf,
  deletePdfPages,
  extractPdfTextForAi,
  fillFormFields,
  formatUntrustedPdfContext,
  isPdfTabUrl,
  mergePdfs,
  reorderPdfPages,
  rotatePdfPage,
  splitPdf,
} from "../index";

async function makePdf(pages: number): Promise<Uint8Array> {
  const doc = await PDFDocument.create();
  for (let i = 0; i < pages; i += 1) {
    doc.addPage([400, 600]);
  }
  return doc.save();
}

describe("pdf local marking and page tools (pdf-lib)", () => {
  it("detects PDF URLs accurately", () => {
    expect(isPdfTabUrl("https://example.com/report.pdf?download=1")).toBe(true);
    expect(isPdfTabUrl("file:///C:/Users/demo/paper.PDF")).toBe(true);
    expect(isPdfTabUrl("https://example.com/index.html")).toBe(false);
  });

  it("applies highlight, freehand stroke, text note, and signature locally", async () => {
    let bytes = await makePdf(1);
    bytes = await addHighlight(bytes, 0, { x: 20, y: 500, width: 120, height: 14 });
    bytes = await addFreehandStroke(bytes, 0, [
      { x: 10, y: 10 },
      { x: 40, y: 40 },
    ]);
    bytes = await addTextNote(bytes, 0, 20, 450, "Review note");
    bytes = await addSignatureText(bytes, 0, 20, 80, "Reynan");

    const loaded = await PDFDocument.load(bytes);
    expect(loaded.getPageCount()).toBe(1);
  });

  it("merges, splits, reorders, rotates, deletes, and compresses pages locally", async () => {
    const a = await makePdf(2);
    const b = await makePdf(1);
    const merged = await mergePdfs([a, b]);
    expect((await PDFDocument.load(merged)).getPageCount()).toBe(3);

    const split = await splitPdf(merged, [0, 2]);
    expect((await PDFDocument.load(split)).getPageCount()).toBe(2);

    const reordered = await reorderPdfPages(merged, [2, 1, 0]);
    expect((await PDFDocument.load(reordered)).getPageCount()).toBe(3);

    const rotated = await rotatePdfPage(merged, 0, 90);
    expect((await PDFDocument.load(rotated)).getPage(0).getRotation().angle).toBe(90);

    const deleted = await deletePdfPages(merged, [1]);
    expect((await PDFDocument.load(deleted)).getPageCount()).toBe(2);

    const compressed = await compressPdf(merged);
    expect((await PDFDocument.load(compressed)).getPageCount()).toBe(3);

    const filled = await fillFormFields(compressed, { missing: "value" });
    expect((await PDFDocument.load(filled)).getPageCount()).toBe(3);
  });

  it("formats bounded untrusted PDF text for Work / Ask-AI and closes documents", async () => {
    vi.spyOn(commands, "pdfExtractText").mockResolvedValue({
      document_id: "pdf-1",
      text: "Hello from PDF",
      truncated: false,
    });
    vi.spyOn(commands, "pdfClose").mockResolvedValue(true);

    const extracted = await extractPdfTextForAi("pdf-1");
    expect(extracted?.text).toBe("Hello from PDF");
    expect(formatUntrustedPdfContext("report.pdf", extracted!)).toContain(
      "[Untrusted PDF document: report.pdf]",
    );
    expect(await closePdfDocument("pdf-1")).toBe(true);
  });
});
