export { createScreenshotStore } from "./lib/screenshot-store.svelte";
// The overlay (chooser, region picker, markup editor) loads only once a
// screenshot starts, so it stays out of the browser's startup code.
export const loadScreenshotOverlay = () => import("./components/ScreenshotOverlay.svelte");
