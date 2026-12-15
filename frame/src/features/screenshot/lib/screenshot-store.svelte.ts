import { holdChromeModal } from "$domain/surface";
import type { ScreenshotCapturedView, ScreenshotModeView } from "$shared/ipc/bindings";

export type ScreenshotPhase = "idle" | "chooser" | "capturing" | "region" | "editor";

export type ScreenshotStore = ReturnType<typeof createScreenshotStore>;

export function createScreenshotStore() {
  let phase = $state<ScreenshotPhase>("idle");
  let dataUrl = $state<string | null>(null);
  let error = $state<string | null>(null);
  let mode = $state<ScreenshotModeView>("visible");
  let release: (() => void) | null = null;

  /**
   * Pages are native views above the chrome, so the chooser, the region
   * picker and the editor hold them off the screen. A capture needs the page
   * back, so it lets go.
   */
  function enter(next: ScreenshotPhase) {
    phase = next;
    const covers = next === "chooser" || next === "region" || next === "editor";
    if (covers && !release) release = holdChromeModal();
    if (!covers && release) {
      release();
      release = null;
    }
  }

  function openChooser() {
    error = null;
    dataUrl = null;
    enter("chooser");
  }

  function beginCapture(nextMode: ScreenshotModeView) {
    mode = nextMode;
    error = null;
    dataUrl = null;
    enter("capturing");
  }

  function onCaptured(payload: ScreenshotCapturedView) {
    mode = payload.mode;
    if (!payload.png_base64) {
      error = payload.error ?? "capture_failed";
      enter("idle");
      return;
    }
    error = null;
    dataUrl = `data:image/png;base64,${payload.png_base64}`;
    enter(payload.mode === "region" ? "region" : "editor");
  }

  function applyRegionCrop(croppedDataUrl: string) {
    dataUrl = croppedDataUrl;
    enter("editor");
  }

  function close() {
    enter("idle");
    dataUrl = null;
    error = null;
  }

  return {
    phase: () => phase,
    dataUrl: () => dataUrl,
    error: () => error,
    mode: () => mode,
    openChooser,
    beginCapture,
    onCaptured,
    applyRegionCrop,
    close,
  };
}
