import { describe, expect, test } from "vitest";
import {
  MARQUEE_GAP_PX,
  MARQUEE_PAUSE_MS,
  MARQUEE_SPEED_PX_PER_SEC,
  planMarquee,
  sampleMarquee,
} from "../lib/marquee";

describe("planMarquee", () => {
  test("stays inactive when the title fits or is within sub-pixel tolerance", () => {
    expect(planMarquee({ textWidth: 100, boxWidth: 120 }).active).toBe(false);
    expect(planMarquee({ textWidth: 120, boxWidth: 120 }).active).toBe(false);
    expect(planMarquee({ textWidth: 120.8, boxWidth: 120 }).active).toBe(false);
  });

  test("stays inactive when disabled, under reduced motion, or with invalid inputs", () => {
    expect(planMarquee({ textWidth: 240, boxWidth: 120, active: false }).active).toBe(false);
    expect(planMarquee({ textWidth: 240, boxWidth: 120, reducedMotion: true }).active).toBe(false);
    expect(planMarquee({ textWidth: 0, boxWidth: 120 }).active).toBe(false);
    expect(planMarquee({ textWidth: 240, boxWidth: 0 }).active).toBe(false);
    expect(planMarquee({ textWidth: 240, boxWidth: 120, speed: 0 }).active).toBe(false);
    expect(planMarquee({ textWidth: Number.NaN, boxWidth: 120 }).active).toBe(false);
  });

  test("computes distance, duration, pause fraction, and direction sign", () => {
    const ltr = planMarquee({ textWidth: 220, boxWidth: 120, speed: 40, pauseMs: 1000, gapPx: 20 });
    expect(ltr.active).toBe(true);
    expect(ltr.distancePx).toBe(240);
    expect(ltr.signedDistancePx).toBe(-240);
    expect(ltr.scrollMs).toBe(6000);
    expect(ltr.cycleMs).toBe(7000);
    expect(ltr.pauseFraction).toBeCloseTo(1 / 7, 6);

    const rtl = planMarquee({
      textWidth: 220,
      boxWidth: 120,
      speed: 40,
      pauseMs: 1000,
      gapPx: 20,
      rtl: true,
    });
    expect(rtl.signedDistancePx).toBe(240);
  });

  test("uses calm defaults for speed, pause, and gap", () => {
    const plan = planMarquee({ textWidth: 200, boxWidth: 100 });
    expect(plan.distancePx).toBe(200 + MARQUEE_GAP_PX);
    expect(plan.pauseMs).toBe(MARQUEE_PAUSE_MS);
    expect(plan.scrollMs).toBeCloseTo(((200 + MARQUEE_GAP_PX) / MARQUEE_SPEED_PX_PER_SEC) * 1000);
  });
});

describe("sampleMarquee", () => {
  const base = { textWidth: 220, boxWidth: 120, speed: 40, pauseMs: 1000, gapPx: 20 };

  test("returns idle when inactive or under reduced motion", () => {
    expect(sampleMarquee({ ...base, active: false }, 2000)).toEqual({
      phase: "idle",
      offsetPx: 0,
      progress: 0,
    });
    expect(sampleMarquee({ ...base, reducedMotion: true }, 2000)).toEqual({
      phase: "idle",
      offsetPx: 0,
      progress: 0,
    });
  });

  test("cycles through pause, constant-speed scroll, and pause again", () => {
    // Initial 1s pause
    expect(sampleMarquee(base, 0, 0)).toEqual({ phase: "pause", offsetPx: 0, progress: 0 });
    expect(sampleMarquee(base, 999, 0)).toEqual({ phase: "pause", offsetPx: 0, progress: 0 });

    // Halfway through the 6s scroll (t = 1000 + 3000 = 4000)
    const mid = sampleMarquee(base, 4000, 0);
    expect(mid.phase).toBe("scroll");
    expect(mid.progress).toBeCloseTo(0.5, 6);
    expect(mid.offsetPx).toBeCloseTo(-120, 6);

    // Next cycle starts with pause again at t = 7000
    expect(sampleMarquee(base, 7000, 0)).toEqual({ phase: "pause", offsetPx: 0, progress: 0 });
    expect(sampleMarquee(base, 7500, 0)).toEqual({ phase: "pause", offsetPx: 0, progress: 0 });

    // Second cycle halfway scroll (t = 7000 + 1000 + 3000 = 11000)
    const mid2 = sampleMarquee(base, 11000, 0);
    expect(mid2.phase).toBe("scroll");
    expect(mid2.offsetPx).toBeCloseTo(-120, 6);
  });

  test("scrolls in the positive X direction in RTL", () => {
    const mid = sampleMarquee({ ...base, rtl: true }, 4000, 0);
    expect(mid.phase).toBe("scroll");
    expect(mid.offsetPx).toBeCloseTo(120, 6);
  });
});
