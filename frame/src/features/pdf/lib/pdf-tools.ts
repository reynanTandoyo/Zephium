// pdf-lib loads with the first call, so importing this module costs nothing.

export async function mergePdfs(buffers: readonly Uint8Array[]): Promise<Uint8Array> {
  const { PDFDocument } = await import("pdf-lib");
  const merged = await PDFDocument.create();
  for (const buf of buffers) {
    const src = await PDFDocument.load(buf);
    const copied = await merged.copyPages(src, src.getPageIndices());
    for (const page of copied) {
      merged.addPage(page);
    }
  }
  return merged.save();
}

export async function splitPdf(
  pdfBytes: Uint8Array,
  pageIndices: readonly number[],
): Promise<Uint8Array> {
  const { PDFDocument } = await import("pdf-lib");
  const src = await PDFDocument.load(pdfBytes);
  const total = src.getPageCount();
  const valid = pageIndices.filter((i) => Number.isInteger(i) && i >= 0 && i < total);
  const out = await PDFDocument.create();
  if (valid.length > 0) {
    const copied = await out.copyPages(src, valid);
    for (const page of copied) out.addPage(page);
  }
  return out.save();
}

export async function reorderPdfPages(
  pdfBytes: Uint8Array,
  newOrder: readonly number[],
): Promise<Uint8Array> {
  return splitPdf(pdfBytes, newOrder);
}

export async function rotatePdfPage(
  pdfBytes: Uint8Array,
  pageIndex: number,
  deltaDegrees: 90 | 180 | 270,
): Promise<Uint8Array> {
  const { PDFDocument, degrees } = await import("pdf-lib");
  const doc = await PDFDocument.load(pdfBytes);
  const page = doc.getPage(pageIndex);
  const next = (page.getRotation().angle + deltaDegrees) % 360;
  page.setRotation(degrees(next));
  return doc.save();
}

export async function deletePdfPages(
  pdfBytes: Uint8Array,
  indicesToDelete: readonly number[],
): Promise<Uint8Array> {
  const { PDFDocument } = await import("pdf-lib");
  const src = await PDFDocument.load(pdfBytes);
  const drop = new Set(indicesToDelete);
  const keep = src.getPageIndices().filter((i) => !drop.has(i));
  return splitPdf(pdfBytes, keep);
}

export async function compressPdf(pdfBytes: Uint8Array): Promise<Uint8Array> {
  const { PDFDocument } = await import("pdf-lib");
  const doc = await PDFDocument.load(pdfBytes);
  return doc.save({ useObjectStreams: true, addDefaultPage: false });
}

export function isPdfTabUrl(url: string): boolean {
  const lower = url.trim().toLowerCase();
  if (!lower) return false;
  const withoutQuery = lower.split(/[?#]/, 1)[0] ?? "";
  return withoutQuery.endsWith(".pdf");
}
