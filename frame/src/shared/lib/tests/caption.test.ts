import { describe, expect, it } from "vitest";
import { CAPTION_CONTROLS_WIDTH, CAPTION_HEIGHT, captionReserve } from "../caption";

describe("caption", () => {
  it("matches the native window button size", () => {
    expect(CAPTION_CONTROLS_WIDTH).toBe(138);
    expect(CAPTION_HEIGHT).toBe(32);
  });

  it("reserves the width only on Windows", () => {
    expect(captionReserve(true)).toBe(138);
    expect(captionReserve(false)).toBe(0);
  });
});
