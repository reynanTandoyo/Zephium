// Fork (T-812): printing the PDF a reader shows, and only that. Each page is
// drawn once more at print resolution into a still picture; the pictures go
// into a holder at the end of the page and, while the system print dialog is
// open, the print styles in PdfViewer hide everything else. The app's own
// `window.print()` is locked in privileged WebViews, so the dialog is asked
// of the native host, as Mail does (T-740).

import { commands } from "$shared/ipc/bindings";

/** Dots per inch the pages are drawn at for paper. */
const PRINT_DPI = 150;
/** Most pixels one printed page may take, so a huge page cannot exhaust
 *  memory. */
export const MAX_PRINT_PIXELS = 12_000_000;

const PAGE_STYLE = "data-pdf-print-page";
const HOLDER = "data-pdf-print";

/** Draws page `index` (0-based) and returns it as a `data:` picture. */
export type PrintPageRenderer = (index: number) => Promise<string>;

/** The scale a page `width`×`height` points big is drawn at for paper. */
export function printScale(width: number, height: number): number {
  const scale = PRINT_DPI / 72;
  const pixels = width * scale * height * scale;
  if (!(pixels > 0)) return 1;
  return pixels > MAX_PRINT_PIXELS ? scale * Math.sqrt(MAX_PRINT_PIXELS / pixels) : scale;
}

const nativePrint = (): Promise<boolean> => commands.framePrint();

/**
 * Prints `pages` pages. Resolves once the dialog was asked for (true) or
 * when drawing or the dialog failed (false). `stopped` ends drawing early,
 * as when the reader closes.
 */
export async function printPdf(
  doc: Document,
  pages: number,
  render: PrintPageRenderer,
  stopped: () => boolean = () => false,
  print: () => boolean | Promise<boolean> = nativePrint,
): Promise<boolean> {
  doc.querySelector(`[${HOLDER}]`)?.remove();
  doc.querySelector(`[${PAGE_STYLE}]`)?.remove();
  const holder = doc.createElement("div");
  holder.setAttribute(HOLDER, "");
  holder.setAttribute("aria-hidden", "true");
  try {
    for (let index = 0; index < pages; index += 1) {
      const source = await render(index);
      if (stopped()) return false;
      const image = doc.createElement("img");
      image.alt = "";
      image.src = source;
      holder.append(image);
    }
  } catch {
    return false;
  }
  if (stopped()) return false;
  doc.body.append(holder);
  const page = doc.createElement("style");
  page.setAttribute(PAGE_STYLE, "");
  page.textContent = "@page { margin: 0; }";
  doc.head.append(page);
  doc.documentElement.dataset.pdfPrinting = "";

  const view = doc.defaultView;
  const done = () => {
    view?.removeEventListener("afterprint", done);
    holder.remove();
    page.remove();
    delete doc.documentElement.dataset.pdfPrinting;
  };
  view?.addEventListener("afterprint", done);
  try {
    const shown = await print();
    if (shown === false) {
      done();
      return false;
    }
    return true;
  } catch {
    done();
    return false;
  }
}
