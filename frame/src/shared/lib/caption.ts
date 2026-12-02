/**
 * Size of the Windows window buttons (minimize, maximize, close) that slide into
 * the top-right corner of full-window pages, in logical px. From
 * desktop/src/platform/windows_caption_paint.rs: 3 x BUTTON_WIDTH 44 + 2 x PADDING 3,
 * HEIGHT 32. Keep both in step with that file.
 */
export const CAPTION_CONTROLS_WIDTH = 138;
export const CAPTION_HEIGHT = 32;

/** Width a full-window page keeps clear in its top-right corner. */
export function captionReserve(isWindows: boolean): number {
  return isWindows ? CAPTION_CONTROLS_WIDTH : 0;
}
