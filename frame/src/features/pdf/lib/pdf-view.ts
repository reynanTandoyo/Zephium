// Fork (T-812): the reader's view arithmetic: zoom steps, fitting a page to
// the width, which page is in view, the page box and which links may open.

/** Zoom levels the buttons and keys step through. */
const ZOOM_STEPS = [
  0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5,
] as const;
export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 5;

function clampZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return 1;
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
}

/** The next step above `zoom`. */
export function zoomIn(zoom: number): number {
  return ZOOM_STEPS.find((step) => step > zoom + 0.001) ?? MAX_ZOOM;
}

/** The next step below `zoom`. */
export function zoomOut(zoom: number): number {
  for (let at = ZOOM_STEPS.length - 1; at >= 0; at -= 1) {
    const step = ZOOM_STEPS[at]!;
    if (step < zoom - 0.001) return step;
  }
  return MIN_ZOOM;
}

/** The zoom at which a page `pageWidth` wide (at 100%) fills `available`
 *  pixels less `gutter` on each side. */
export function fitWidth(available: number, pageWidth: number, gutter: number): number {
  if (!(available > 0) || !(pageWidth > 0)) return 1;
  return clampZoom((available - 2 * gutter) / pageWidth);
}

/** Tops of pages `heights` tall, stacked with `gap` between and `gap` above
 *  the first. One more entry gives the end of the last page. */
export function pageTops(heights: readonly number[], gap: number): number[] {
  const tops = [gap];
  for (const height of heights) tops.push(tops[tops.length - 1]! + height + gap);
  return tops;
}

/** The 1-based page under the middle of a view scrolled to `scrollTop` and
 *  `viewHeight` tall, given each page's top. */
export function pageInView(tops: readonly number[], scrollTop: number, viewHeight: number): number {
  const pages = tops.length - 1;
  if (pages <= 0) return 0;
  const middle = scrollTop + viewHeight / 3;
  let low = 0;
  let high = pages - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (tops[mid]! <= middle) low = mid;
    else high = mid - 1;
  }
  return low + 1;
}

/** A page number typed into the page box, or null when it names none. */
export function parsePageInput(text: string, total: number): number | null {
  const trimmed = text.trim();
  if (!/^\d{1,7}$/u.test(trimmed)) return null;
  const page = Number(trimmed);
  return page >= 1 && page <= total ? page : null;
}

/** A link inside a PDF may open only an ordinary web address; anything else
 *  (javascript:, file:, data:, custom schemes) is refused. */
export function safeExternalUrl(url: unknown): string | null {
  if (typeof url !== "string" || url.length > 8192) return null;
  try {
    const parsed = new URL(url);
    return parsed.protocol === "http:" || parsed.protocol === "https:" ? parsed.href : null;
  } catch {
    return null;
  }
}

/** Quarter turns the view may take. */
export type Rotation = 0 | 90 | 180 | 270;

export function rotateClockwise(rotation: Rotation): Rotation {
  return ((rotation + 90) % 360) as Rotation;
}
