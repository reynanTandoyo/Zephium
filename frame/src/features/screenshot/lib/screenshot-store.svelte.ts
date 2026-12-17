import { holdChromeModal } from "$domain/surface";
import type { ScreenshotCapturedView, ScreenshotModeView } from "$shared/ipc/bindings";

export type ScreenshotPhase = "idle" | "capturing" | "region" | "editor";

export type ScreenshotStore = ReturnType<typeof createScreenshotStore>;

export function createScreenshotStore() {
  let phase = $state<ScreenshotPhase>("idle");
  let dataUrl = $state<string | null>(null);
  let error = $state<string | null>(null);
  let mode = $state<ScreenshotModeView>("visible");
  // Counts ended editor sessions, so the overlay can tell a new capture from the
  // one before it even when close and the next capture land in the same tick.
  let ended = $state(0);
  let release: (() => void) | null = null;
  let modeHandler: ((mode: ScreenshotModeView) => void) | null = null;

  /**
   * Pages are native views above the chrome, so the region picker and the
   * editor hold them off the screen. A capture needs the page back, so it
   * lets go.
   */
  function enter(next: ScreenshotPhase) {
    phase = next;
    const covers = next === "region" || next === "editor";
    if (covers && !release) release = holdChromeModal();
    if (!covers && release) {
      release();
      release = null;
    }
  }

  /**
   * The app registers what starts a capture, so the overlay can ask for another
   * mode (Full page from the selection bar) without importing app code.
   */
  function onModeRequest(handler: ((mode: ScreenshotModeView) => void) | null) {
    modeHandler = handler;
  }

  function requestMode(next: ScreenshotModeView) {
    modeHandler?.(next);
  }

  function beginCapture(nextMode: ScreenshotModeView) {
    ended += 1;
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
    ended += 1;
    enter("idle");
    dataUrl = null;
    error = null;
  }

  return {
    phase: () => phase,
    dataUrl: () => dataUrl,
    error: () => error,
    mode: () => mode,
    ended: () => ended,
    onModeRequest,
    requestMode,
    beginCapture,
    onCaptured,
    applyRegionCrop,
    close,
  };
}
