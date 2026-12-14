export { default as ScreenshotOverlay } from "./components/ScreenshotOverlay.svelte";
export {
  createScreenshotStore,
  type ScreenshotPhase,
  type ScreenshotStore,
} from "./lib/screenshot-store.svelte";
export {
  MARKUP_COLOR_TOKENS,
  cropImageToDataUrl,
  drawShape,
  normalizeCropBox,
  renderAnnotatedCanvas,
  resolveTokenColor,
  type CropBox,
  type MarkupColorToken,
  type MarkupShape,
  type MarkupTool,
  type Point,
} from "./lib/markup-model";
