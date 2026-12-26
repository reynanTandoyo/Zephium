import { holdChromeModal } from "$domain/surface";
import type { ScreenshotCapturedView, ScreenshotModeView } from "$shared/ipc/bindings";

export type ScreenshotPhase = "idle" | "capturing" | "region" | "editor";

/** Longer than the engine's own limit, which answers every capture. */
const ANSWER_LIMIT_MS = 25_000;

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
  let expired: ReturnType<typeof setTimeout> | undefined;
  /** Captures that were given up; the answer each still gets is thrown away. */
  let owed: { mode: ScreenshotModeView; until: number }[] = [];

  function giveUp() {
    if (phase === "capturing") owed.push({ mode, until: Date.now() + ANSWER_LIMIT_MS });
  }

  /** Whether this answer belongs to a capture that was given up. */
  function settleOwed(answered: ScreenshotModeView): boolean {
    owed = owed.filter((entry) => entry.until > Date.now());
    const at = owed.findIndex((entry) => entry.mode === answered);
    if (at < 0) return false;
    owed.splice(at, 1);
    return true;
  }

  /**
   * Pages are native views above the chrome, so the region picker and the
   * editor hold them off the screen. A capture needs the page back, so it
   * lets go.
   */
  function enter(next: ScreenshotPhase) {
    phase = next;
    clearTimeout(expired);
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

  /** `onExpired` tells the person when no answer comes at all. */
  function beginCapture(nextMode: ScreenshotModeView, onExpired?: () => void) {
    giveUp();
    ended += 1;
    mode = nextMode;
    error = null;
    dataUrl = null;
    enter("capturing");
    expired = setTimeout(() => {
      error = "capture_failed";
      enter("idle");
      onExpired?.();
    }, ANSWER_LIMIT_MS);
  }

  /**
   * Whether the answer was used. One that comes after a cancel, or while a
   * picture is being worked on, changes nothing (T-1247).
   */
  function onCaptured(payload: ScreenshotCapturedView): boolean {
    if (settleOwed(payload.mode)) return false;
    if (phase !== "idle" && phase !== "capturing") return false;
    if (phase === "capturing" && payload.mode !== mode) return false;
    mode = payload.mode;
    if (!payload.png_base64) {
      error = payload.error ?? "capture_failed";
      enter("idle");
      return true;
    }
    error = null;
    dataUrl = `data:image/png;base64,${payload.png_base64}`;
    enter(payload.mode === "region" ? "region" : "editor");
    return true;
  }

  function applyRegionCrop(croppedDataUrl: string) {
    dataUrl = croppedDataUrl;
    enter("editor");
  }

  function close() {
    giveUp();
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
