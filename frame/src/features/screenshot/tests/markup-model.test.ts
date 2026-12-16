import { describe, expect, it } from "vitest";
import {
  drawShape,
  HIGHLIGHTER_STRENGTHS,
  HIGHLIGHTER_WIDTHS,
  normalizeCropBox,
  type MarkupShape,
  resolveTokenColor,
  scaleForImage,
  STROKE_WIDTHS,
  TEXT_SIZES,
} from "../lib/markup-model";

type Op = {
  name: string;
  args: unknown[];
  alpha: number;
  lineWidth: number;
  lineCap: string;
  lineJoin: string;
  strokeStyle: string;
  fillStyle: string;
};

/** A 2D context stub that records every drawing call with the style state in force at the time. */
function recordingContext() {
  const ops: Op[] = [];
  const record = (name: string, args: unknown[] = []) => {
    ops.push({
      name,
      args,
      alpha: ctx.globalAlpha,
      lineWidth: ctx.lineWidth,
      lineCap: ctx.lineCap,
      lineJoin: ctx.lineJoin,
      strokeStyle: ctx.strokeStyle,
      fillStyle: ctx.fillStyle,
    });
  };
  const ctx = {
    strokeStyle: "",
    fillStyle: "",
    lineWidth: 1,
    lineCap: "butt",
    lineJoin: "miter",
    globalAlpha: 1,
    font: "",
    textBaseline: "alphabetic",
    save: () => record("save"),
    restore: () => record("restore"),
    beginPath: () => record("beginPath"),
    moveTo: (x: number, y: number) => record("moveTo", [x, y]),
    lineTo: (x: number, y: number) => record("lineTo", [x, y]),
    closePath: () => record("closePath"),
    stroke: () => record("stroke"),
    fill: () => record("fill"),
    strokeRect: (x: number, y: number, w: number, h: number) => record("strokeRect", [x, y, w, h]),
    ellipse: (...args: number[]) => record("ellipse", args),
    fillText: (text: string, x: number, y: number) => record("fillText", [text, x, y]),
  };
  return { ctx: ctx as unknown as CanvasRenderingContext2D, ops };
}

const token = (t: string) => t;

/** Returns the first moveTo of each filled path, which is the tip of each arrow head. */
function filledPathStarts(ops: Op[]): unknown[][] {
  const starts: unknown[][] = [];
  let current: unknown[] | null = null;
  for (const op of ops) {
    if (op.name === "beginPath") current = null;
    if (op.name === "moveTo" && current === null) current = op.args;
    if (op.name === "fill" && current) starts.push(current);
  }
  return starts;
}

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

  it("exports the toolbar option tables", () => {
    expect(STROKE_WIDTHS).toEqual({ thin: 2, medium: 4, thick: 8 });
    expect(HIGHLIGHTER_WIDTHS).toEqual({ thin: 12, medium: 20, thick: 32 });
    expect(HIGHLIGHTER_STRENGTHS).toEqual({ light: 0.2, medium: 0.35, strong: 0.55 });
    expect(TEXT_SIZES).toEqual({ small: 18, medium: 28, large: 40 });
  });

  it("scales markup sizes with the image width, clamped to [1, 3]", () => {
    expect(scaleForImage(640)).toBe(1);
    expect(scaleForImage(1280)).toBe(1);
    expect(scaleForImage(2560)).toBe(2);
    expect(scaleForImage(3840)).toBe(3);
    expect(scaleForImage(7680)).toBe(3);
    expect(scaleForImage(0)).toBe(1);
    expect(scaleForImage(Number.NaN)).toBe(1);
  });

  it("draws one head at the tip for a plain arrow (missing head means end)", () => {
    const { ctx, ops } = recordingContext();
    const shape: MarkupShape = {
      kind: "arrow",
      from: { x: 100, y: 100 },
      to: { x: 300, y: 200 },
      color: "danger",
      width: 4,
    };
    drawShape(ctx, shape, token);
    expect(filledPathStarts(ops)).toEqual([[300, 200]]);
  });

  it("draws two heads for a double arrow, at both ends", () => {
    const { ctx, ops } = recordingContext();
    const shape: MarkupShape = {
      kind: "arrow",
      from: { x: 100, y: 100 },
      to: { x: 300, y: 200 },
      color: "danger",
      width: 4,
      head: "both",
    };
    drawShape(ctx, shape, token);
    expect(ops.filter((op) => op.name === "fill")).toHaveLength(2);
    expect(filledPathStarts(ops)).toEqual([
      [300, 200],
      [100, 100],
    ]);
    expect(ops.filter((op) => op.name === "stroke")).toHaveLength(1);
  });

  it("draws the shaft but no head for head 'none'", () => {
    const { ctx, ops } = recordingContext();
    const shape: MarkupShape = {
      kind: "arrow",
      from: { x: 100, y: 100 },
      to: { x: 300, y: 200 },
      color: "danger",
      width: 4,
      head: "none",
    };
    drawShape(ctx, shape, token);
    expect(ops.filter((op) => op.name === "fill")).toHaveLength(0);
    expect(ops.filter((op) => op.name === "stroke")).toHaveLength(1);
  });

  it("draws an ellipse on the box centre with half sizes for a box dragged backwards", () => {
    const { ctx, ops } = recordingContext();
    const shape: MarkupShape = {
      kind: "ellipse",
      x: 300,
      y: 200,
      width: -200,
      height: -100,
      color: "accent",
      strokeWidth: 8,
    };
    drawShape(ctx, shape, token);
    const ellipse = ops.find((op) => op.name === "ellipse");
    expect(ellipse?.args).toEqual([200, 150, 100, 50, 0, 0, Math.PI * 2]);
    expect(ellipse?.lineWidth).toBe(8);
    expect(ellipse?.strokeStyle).toBe("accent");
    expect(ops.some((op) => op.name === "strokeRect")).toBe(false);
  });

  it("skips an ellipse whose half sizes are both under 1", () => {
    const { ctx, ops } = recordingContext();
    const shape: MarkupShape = {
      kind: "ellipse",
      x: 10,
      y: 10,
      width: 1,
      height: 1,
      color: "ink",
      strokeWidth: 4,
    };
    drawShape(ctx, shape, token);
    expect(ops.some((op) => op.name === "ellipse")).toBe(false);
  });

  it("draws a pen stroke as an opaque polyline with round caps and joins", () => {
    const { ctx, ops } = recordingContext();
    const shape: MarkupShape = {
      kind: "pen",
      points: [
        { x: 10, y: 10 },
        { x: 20, y: 30 },
        { x: 40, y: 25 },
      ],
      color: "success",
      width: 8,
    };
    drawShape(ctx, shape, token);
    const stroke = ops.find((op) => op.name === "stroke");
    expect(stroke).toBeDefined();
    expect(stroke?.alpha).toBe(1);
    expect(stroke?.lineWidth).toBe(8);
    expect(stroke?.lineCap).toBe("round");
    expect(stroke?.lineJoin).toBe("round");
    expect(stroke?.strokeStyle).toBe("success");
    const lines = ops.filter((op) => op.name === "moveTo" || op.name === "lineTo");
    expect(lines.map((op) => op.args)).toEqual([
      [10, 10],
      [20, 30],
      [40, 25],
    ]);
  });

  it("uses the given opacity for a highlighter and 0.35 when it is missing", () => {
    const points = [
      { x: 0, y: 0 },
      { x: 50, y: 0 },
    ];
    const given = recordingContext();
    drawShape(
      given.ctx,
      { kind: "highlighter", points, color: "warning", width: 20, opacity: 0.55 },
      token,
    );
    expect(given.ops.find((op) => op.name === "stroke")?.alpha).toBe(0.55);

    const missing = recordingContext();
    drawShape(missing.ctx, { kind: "highlighter", points, color: "warning", width: 20 }, token);
    expect(missing.ops.find((op) => op.name === "stroke")?.alpha).toBe(0.35);
  });

  it("does not stroke a pen or highlighter with a single point", () => {
    const { ctx, ops } = recordingContext();
    drawShape(ctx, { kind: "pen", points: [{ x: 5, y: 5 }], color: "ink", width: 4 }, token);
    expect(ops.some((op) => op.name === "stroke")).toBe(false);
  });
});
