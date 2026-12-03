export const MARQUEE_SPEED_PX_PER_SEC = 36;
export const MARQUEE_PAUSE_MS = 1000;
export const MARQUEE_GAP_PX = 32;
const MARQUEE_OVERFLOW_EPSILON_PX = 1;

type MarqueePhase = "idle" | "pause" | "scroll";

export interface MarqueeConfig {
  textWidth: number;
  boxWidth: number;
  speed?: number;
  pauseMs?: number;
  gapPx?: number;
  rtl?: boolean;
  active?: boolean;
  reducedMotion?: boolean;
}

export interface MarqueePlan {
  active: boolean;
  distancePx: number;
  signedDistancePx: number;
  pauseMs: number;
  scrollMs: number;
  cycleMs: number;
  pauseFraction: number;
}

export interface MarqueeState {
  phase: MarqueePhase;
  offsetPx: number;
  progress: number;
}

const INACTIVE_PLAN: MarqueePlan = {
  active: false,
  distancePx: 0,
  signedDistancePx: 0,
  pauseMs: 0,
  scrollMs: 0,
  cycleMs: 0,
  pauseFraction: 0,
};

export function planMarquee(config: MarqueeConfig): MarqueePlan {
  const {
    textWidth,
    boxWidth,
    speed = MARQUEE_SPEED_PX_PER_SEC,
    pauseMs = MARQUEE_PAUSE_MS,
    gapPx = MARQUEE_GAP_PX,
    rtl = false,
    active = true,
    reducedMotion = false,
  } = config;

  if (!active || reducedMotion) return INACTIVE_PLAN;
  if (
    !Number.isFinite(textWidth) ||
    !Number.isFinite(boxWidth) ||
    !Number.isFinite(speed) ||
    !Number.isFinite(pauseMs) ||
    !Number.isFinite(gapPx)
  ) {
    return INACTIVE_PLAN;
  }
  if (textWidth <= 0 || boxWidth <= 0 || speed <= 0 || pauseMs < 0 || gapPx < 0) {
    return INACTIVE_PLAN;
  }
  if (textWidth <= boxWidth + MARQUEE_OVERFLOW_EPSILON_PX) {
    return INACTIVE_PLAN;
  }

  const distancePx = textWidth + gapPx;
  const signedDistancePx = rtl ? distancePx : -distancePx;
  const scrollMs = (distancePx / speed) * 1000;
  const cycleMs = pauseMs + scrollMs;
  const pauseFraction = cycleMs > 0 ? pauseMs / cycleMs : 0;

  return {
    active: true,
    distancePx,
    signedDistancePx,
    pauseMs,
    scrollMs,
    cycleMs,
    pauseFraction,
  };
}

export function sampleMarquee(config: MarqueeConfig, nowMs: number, startedAtMs = 0): MarqueeState {
  const plan = planMarquee(config);
  if (!plan.active || !Number.isFinite(nowMs) || !Number.isFinite(startedAtMs)) {
    return { phase: "idle", offsetPx: 0, progress: 0 };
  }

  const elapsed = Math.max(0, nowMs - startedAtMs);
  const inCycle = elapsed % plan.cycleMs;

  if (inCycle < plan.pauseMs) {
    return { phase: "pause", offsetPx: 0, progress: 0 };
  }

  const progress = plan.scrollMs > 0 ? (inCycle - plan.pauseMs) / plan.scrollMs : 0;
  return {
    phase: "scroll",
    offsetPx: progress * plan.signedDistancePx,
    progress,
  };
}
