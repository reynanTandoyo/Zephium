export const loadPdfViewer = () => import("./components/PdfViewer.svelte");
export const loadPdfPreview = () => import("./components/PdfPreview.svelte");
export { default as PdfTabGroup } from "./components/PdfTabGroup.svelte";
export {
  getPdfPaperMode,
  setPdfPaperMode,
  togglePdfPaperMode,
  pdfCanvasPaperFilter,
} from "./lib/paper-mode";
export {
  isPdfTabUrl,
  mergePdfs,
  splitPdf,
  reorderPdfPages,
  rotatePdfPage,
  deletePdfPages,
  compressPdf,
} from "./lib/pdf-tools";
export {
  addHighlight,
  addFreehandStroke,
  addTextNote,
  fillFormFields,
  addSignatureText,
} from "./lib/pdf-marking";
export { closePdfDocument, extractPdfTextForAi, formatUntrustedPdfContext } from "./lib/pdf-host";
