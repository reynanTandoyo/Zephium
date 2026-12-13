import { commands, type PdfDocumentMetaView, type PdfTextExtractView } from "$shared/ipc/bindings";

const CHUNK_SIZE = 2 * 1024 * 1024;
/** The host never holds more than this; a larger total is refused. */
const MAX_TOTAL = 128 * 1024 * 1024;

function decodeBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

/** The PDF a tab's reader shows (a web page's PDF or a file opened from this
 *  computer), registered with the host; null when the tab has none. */
export async function openTabPdf(
  tab: string,
): Promise<{ meta: PdfDocumentMetaView; bytes: Uint8Array } | null> {
  const meta = await commands.pdfTabDocument(tab);
  if (!meta) return null;
  const bytes = await readAllPdfBytes(meta.document_id, meta.byte_len);
  if (!bytes) {
    await commands.pdfClose(meta.document_id);
    return null;
  }
  return { meta, bytes };
}

async function readAllPdfBytes(documentId: string, total: number): Promise<Uint8Array | null> {
  if (!(total > 0) || total > MAX_TOTAL) return null;
  const merged = new Uint8Array(total);
  let offset = 0;
  while (offset < total) {
    const chunk = await commands.pdfReadChunk(documentId, offset, CHUNK_SIZE);
    if (!chunk) return null;
    const part = decodeBase64(chunk.base64);
    if (part.length === 0 || offset + part.length > total) return null;
    merged.set(part, offset);
    offset += part.length;
    if (chunk.done) break;
  }
  return offset === total ? merged : null;
}

/** Asks the person for a PDF on this computer and opens it in a new tab.
 *  False when they cancelled or it could not be opened. */
export async function openLocalPdf(): Promise<boolean> {
  const result = await commands.pdfOpenFile();
  return result.status === "ok" && result.data;
}

/** Saves where the person chose before for this document, asking the first
 *  time. False when they cancelled; throws when the write failed. */
export async function savePdfDocument(documentId: string): Promise<boolean> {
  const result = await commands.pdfSave(documentId);
  if (result.status !== "ok") throw new Error(result.error);
  return result.data;
}

/** Saves a copy where the person chooses. */
export async function savePdfDocumentAs(documentId: string): Promise<boolean> {
  const result = await commands.pdfSaveAs(documentId);
  if (result.status !== "ok") throw new Error(result.error);
  return result.data;
}

export async function closePdfDocument(documentId: string): Promise<boolean> {
  return commands.pdfClose(documentId);
}

/** Bounded, untrusted plain-text extraction for Work and Ask-AI (`T-290`). */
export async function extractPdfTextForAi(documentId: string): Promise<PdfTextExtractView | null> {
  return commands.pdfExtractText(documentId);
}

export function formatUntrustedPdfContext(filename: string, extract: PdfTextExtractView): string {
  const note = extract.truncated ? " (truncated)" : "";
  return `[Untrusted PDF document: ${filename}${note}]\n${extract.text}`;
}
