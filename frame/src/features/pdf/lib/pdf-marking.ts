// pdf-lib loads with the first call, so importing this module costs nothing.

export type PdfRect = { x: number; y: number; width: number; height: number };
export type PdfPoint = { x: number; y: number };
export type PdfRgb = { r: number; g: number; b: number };

const DEFAULT_HIGHLIGHT: PdfRgb = { r: 1, g: 0.92, b: 0.23 };
const DEFAULT_INK: PdfRgb = { r: 0.1, g: 0.1, b: 0.1 };

export async function addHighlight(
  pdfBytes: Uint8Array,
  pageIndex: number,
  rect: PdfRect,
  color: PdfRgb = DEFAULT_HIGHLIGHT,
): Promise<Uint8Array> {
  const { PDFDocument, rgb } = await import("pdf-lib");
  const doc = await PDFDocument.load(pdfBytes);
  const page = doc.getPage(pageIndex);
  page.drawRectangle({
    x: rect.x,
    y: rect.y,
    width: rect.width,
    height: rect.height,
    color: rgb(color.r, color.g, color.b),
    opacity: 0.35,
  });
  return doc.save();
}

export async function addFreehandStroke(
  pdfBytes: Uint8Array,
  pageIndex: number,
  points: readonly PdfPoint[],
  color: PdfRgb = DEFAULT_INK,
  thickness = 2,
): Promise<Uint8Array> {
  const { PDFDocument, rgb } = await import("pdf-lib");
  if (points.length < 2) return pdfBytes;
  const doc = await PDFDocument.load(pdfBytes);
  const page = doc.getPage(pageIndex);
  for (let i = 1; i < points.length; i += 1) {
    const start = points[i - 1]!;
    const end = points[i]!;
    page.drawLine({
      start,
      end,
      thickness,
      color: rgb(color.r, color.g, color.b),
    });
  }
  return doc.save();
}

export async function addTextNote(
  pdfBytes: Uint8Array,
  pageIndex: number,
  x: number,
  y: number,
  text: string,
  size = 11,
): Promise<Uint8Array> {
  const { PDFDocument, StandardFonts, rgb } = await import("pdf-lib");
  const doc = await PDFDocument.load(pdfBytes);
  const page = doc.getPage(pageIndex);
  const font = await doc.embedFont(StandardFonts.Helvetica);
  page.drawText(text, {
    x,
    y,
    size,
    font,
    color: rgb(0.12, 0.12, 0.14),
  });
  return doc.save();
}

export async function fillFormFields(
  pdfBytes: Uint8Array,
  values: Record<string, string | boolean>,
): Promise<Uint8Array> {
  const { PDFDocument } = await import("pdf-lib");
  const doc = await PDFDocument.load(pdfBytes);
  const form = doc.getForm();
  for (const [name, value] of Object.entries(values)) {
    try {
      if (typeof value === "boolean") {
        const box = form.getCheckBox(name);
        if (value) box.check();
        else box.uncheck();
      } else {
        form.getTextField(name).setText(value);
      }
    } catch {
      // Skip fields not present or incompatible in the document.
    }
  }
  return doc.save();
}

export async function addSignatureText(
  pdfBytes: Uint8Array,
  pageIndex: number,
  x: number,
  y: number,
  signerName: string,
): Promise<Uint8Array> {
  const { PDFDocument, StandardFonts, rgb } = await import("pdf-lib");
  const doc = await PDFDocument.load(pdfBytes);
  const page = doc.getPage(pageIndex);
  const font = await doc.embedFont(StandardFonts.TimesRomanItalic);
  page.drawText(signerName, {
    x,
    y,
    size: 18,
    font,
    color: rgb(0.08, 0.16, 0.45),
  });
  return doc.save();
}
