import { commands, type PdfDocumentMetaView, type PdfTextExtractView } from "$shared/ipc/bindings";

const CHUNK_SIZE = 2 * 1024 * 1024;

function decodeBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

function encodeBase64(bytes: Uint8Array): string {
  let bin = "";
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) {
    bin += String.fromCharCode(...bytes.subarray(i, i + step));
  }
  return btoa(bin);
}

export async function openPdfFromDialog(): Promise<{
  meta: PdfDocumentMetaView;
  bytes: Uint8Array;
} | null> {
  const result = await commands.pdfOpenDialog();
  if (result.status !== "ok" || !result.data) return null;
  const meta = result.data;
  const bytes = await readAllPdfBytes(meta.document_id);
  if (!bytes) return null;
  return { meta, bytes };
}

async function readAllPdfBytes(documentId: string): Promise<Uint8Array | null> {
  const chunks: Uint8Array[] = [];
  let offset = 0;
  for (;;) {
    const chunk = await commands.pdfReadChunk(documentId, offset, CHUNK_SIZE);
    if (!chunk) return null;
    const part = decodeBase64(chunk.base64);
    chunks.push(part);
    offset += part.length;
    if (chunk.done || part.length === 0) break;
  }
  const merged = new Uint8Array(offset);
  let pos = 0;
  for (const part of chunks) {
    merged.set(part, pos);
    pos += part.length;
  }
  return merged;
}

export async function savePdfDocument(documentId: string, bytes: Uint8Array): Promise<boolean> {
  const result = await commands.pdfSave(documentId, encodeBase64(bytes));
  return result.status === "ok" && result.data;
}

export async function savePdfDocumentAs(filename: string, bytes: Uint8Array): Promise<boolean> {
  const result = await commands.pdfSaveAs(filename, encodeBase64(bytes));
  return result.status === "ok" && result.data;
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
