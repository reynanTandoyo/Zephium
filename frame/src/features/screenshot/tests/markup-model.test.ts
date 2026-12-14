import { describe, expect, it } from "vitest";
import { normalizeCropBox, resolveTokenColor } from "../lib/markup-model";

describe("markup-model", () => {
  it("normalizes reverse drags and clamps to image bounds", () => {
    expect(normalizeCropBox({ x: 300, y: 200 }, { x: 100, y: 50 }, 800, 600)).toEqual({
      x: 100,
      y: 50,
      width: 200,
      height: 150,
    });
    expect(normalizeCropBox({ x: -20, y: 550 }, { x: 900, y: 700 }, 800, 600)).toEqual({
      x: 0,
      y: 550,
      width: 800,
      height: 50,
    });
  });

  it("rejects tiny or out-of-bounds selections", () => {
    expect(normalizeCropBox({ x: 10, y: 10 }, { x: 12, y: 12 }, 800, 600)).toBeNull();
    expect(normalizeCropBox({ x: 900, y: 900 }, { x: 950, y: 950 }, 800, 600)).toBeNull();
  });

  it("resolves fallback colors for all semantic tokens", () => {
    expect(resolveTokenColor("danger")).toBeTruthy();
    expect(resolveTokenColor("accent")).toBeTruthy();
    expect(resolveTokenColor("warning")).toBeTruthy();
    expect(resolveTokenColor("success")).toBeTruthy();
    expect(resolveTokenColor("ink")).toBeTruthy();
  });
});
