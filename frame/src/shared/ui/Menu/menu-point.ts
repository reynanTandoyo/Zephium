/** Where a context menu opens and which element it gives focus back to. */
export type MenuOpening = { x: number; y: number; opener?: HTMLElement | null };

/** Reads the point and opener from the event right away, while the event
 *  still names its target, so a menu that loads later opens in the same spot. */
export function menuOpening(
  event: MouseEvent | KeyboardEvent | MenuOpening,
): Required<MenuOpening> {
  const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  // A mouse event has x and y too, so it opens at the pointer with focus
  // returning to what had it, as the menu always did.
  if ("x" in event && "y" in event) {
    const opener = "opener" in event && event.opener !== undefined ? event.opener : active;
    return { x: event.x, y: event.y, opener };
  }
  // A key (Menu key, Shift+F10) opens it at the middle of the focused control.
  const target =
    event.currentTarget instanceof HTMLElement
      ? event.currentTarget
      : event.target instanceof HTMLElement
        ? event.target
        : active;
  if (target) {
    const box = target.getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2, opener: target };
  }
  return { x: 16, y: 16, opener: target };
}
