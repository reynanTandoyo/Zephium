import type { ScreenshotCapturedView, ScreenshotModeView } from "$shared/ipc/bindings";

export type ScreenshotPhase = "idle" | "chooser" | "capturing" | "region" | "editor";

export type ScreenshotStore = ReturnType<typeof createScreenshotStore>;

export function createScreenshotStore() {
  let phase = $state<ScreenshotPhase>("idle");
  let dataUrl = $state<string | null>(null);
  let error = $state<string | null>(null);
  let mode = $state<ScreenshotModeView>("visible");

  function openChooser() {
    error = null;
    dataUrl = null;
    phase = "chooser";
  }

  function beginCapture(nextMode: ScreenshotModeView) {
    mode = nextMode;
    error = null;
    dataUrl = null;
    phase = "capturing";
  }

  function onCaptured(payload: ScreenshotCapturedView) {
    mode = payload.mode;
    if (!payload.png_base64) {
      error = payload.error ?? "capture_failed";
      phase = "idle";
      return;
    }
    error = null;
    dataUrl = `data:image/png;base64,${payload.png_base64}`;
    phase = payload.mode === "region" ? "region" : "editor";
  }

  function applyRegionCrop(croppedDataUrl: string) {
    dataUrl = croppedDataUrl;
    phase = "editor";
  }

  function close() {
    phase = "idle";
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
