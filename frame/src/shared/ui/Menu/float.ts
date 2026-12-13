/**
 * Where an open context menu stands, handed to whoever knows how to tell the
 * native window. The shared menu cannot import IPC, so the app that owns the
 * window installs one handler and the menu only reports.
 */
export type MenuRect = { x: number; y: number; width: number; height: number };

let handler: ((rects: MenuRect[]) => void) | null = null;

/** Installs `next` as the handler; the returned function removes only it. */
export function setMenuFloat(next: (rects: MenuRect[]) => void): () => void {
  handler = next;
  return () => {
    if (handler === next) handler = null;
  };
}

/** The rectangles of the surfaces open now; empty once the menu has closed. */
export function reportMenuRects(rects: MenuRect[]): void {
  try {
    handler?.(rects);
  } catch {
    // Telling native where the menu is must never break the menu itself.
  }
}
