export type MarkupTool = "pen" | "arrow" | "shape" | "highlighter" | "text";

export type ArrowHead = "end" | "both" | "none";

export type ShapeForm = "rect" | "ellipse";

export type MarkupColorToken = "danger" | "accent" | "warning" | "success" | "ink";

export const MARKUP_COLOR_TOKENS: readonly MarkupColorToken[] = [
  "danger",
  "accent",
  "warning",
  "success",
  "ink",
];

const TOKEN_CSS_VAR: Record<MarkupColorToken, { cssVar: string; fallback: string }> = {
  danger: { cssVar: "--danger", fallback: "#dc2626" },
  accent: { cssVar: "--accent", fallback: "#2563eb" },
  warning: { cssVar: "--warning", fallback: "#d97706" },
  success: { cssVar: "--success", fallback: "#16a34a" },
  ink: { cssVar: "--fg", fallback: "#111827" },
};

export type Point = { x: number; y: number };

export type MarkupShape =
  | {
      kind: "arrow";
      from: Point;
      to: Point;
      color: MarkupColorToken;
      width: number;
      /** Missing means "end": a head at `to` only. */
      head?: ArrowHead;
    }
  | {
      kind: "rect";
      x: number;
      y: number;
      width: number;
      height: number;
      color: MarkupColorToken;
      strokeWidth: number;
    }
  | {
      kind: "ellipse";
      x: number;
      y: number;
      width: number;
      height: number;
      color: MarkupColorToken;
      strokeWidth: number;
    }
  | { kind: "pen"; points: Point[]; color: MarkupColorToken; width: number }
  | {
      kind: "highlighter";
      points: Point[];
      color: MarkupColorToken;
      width: number;
      /** Missing means 0.35. */
      opacity?: number;
    }
  | { kind: "text"; x: number; y: number; text: string; color: MarkupColorToken; fontSize: number };

/** Stroke widths for pen, arrow and rectangle/ellipse outlines, in image pixels. */
export const STROKE_WIDTHS = { thin: 2, medium: 4, thick: 8 };

/** Highlighter brush widths, in image pixels. */
export const HIGHLIGHTER_WIDTHS = { thin: 12, medium: 20, thick: 32 };

/** Highlighter opacities. */
export const HIGHLIGHTER_STRENGTHS = { light: 0.2, medium: 0.35, strong: 0.55 };

/** Text sizes, in image pixels. */
export const TEXT_SIZES = { small: 18, medium: 28, large: 40 };

export type SizeStep = keyof typeof STROKE_WIDTHS;
export type StrengthStep = keyof typeof HIGHLIGHTER_STRENGTHS;
export type TextSizeStep = keyof typeof TEXT_SIZES;

/** The choices a person makes per tool in the editor's settings flyout. */
export type ToolSettings = {
  pen: { width: SizeStep };
  arrow: { head: ArrowHead; width: SizeStep };
  shape: { form: ShapeForm; width: SizeStep };
  highlighter: { width: SizeStep; strength: StrengthStep };
  text: { size: TextSizeStep };
};

export function defaultToolSettings(): ToolSettings {
  return {
    pen: { width: "medium" },
    arrow: { head: "end", width: "medium" },
    shape: { form: "rect", width: "medium" },
    highlighter: { width: "medium", strength: "medium" },
    text: { size: "medium" },
  };
}

const REFERENCE_IMAGE_WIDTH = 1280;

/**
 * Scale factor for markup sizes, so they look the same on large screenshots.
 * imageWidth / 1280, clamped to [1, 3]. Non-finite input gives 1.
 */
export function scaleForImage(imageWidth: number): number {
  if (!Number.isFinite(imageWidth)) return 1;
  return Math.min(3, Math.max(1, imageWidth / REFERENCE_IMAGE_WIDTH));
}

export type CropBox = { x: number; y: number; width: number; height: number };

export function normalizeCropBox(
  a: Point,
  b: Point,
  maxWidth: number,
  maxHeight: number,
): CropBox | null {
  if (maxWidth <= 0 || maxHeight <= 0) return null;
  const x0 = Math.max(0, Math.min(maxWidth, Math.round(Math.min(a.x, b.x))));
  const y0 = Math.max(0, Math.min(maxHeight, Math.round(Math.min(a.y, b.y))));
  const x1 = Math.max(0, Math.min(maxWidth, Math.round(Math.max(a.x, b.x))));
  const y1 = Math.max(0, Math.min(maxHeight, Math.round(Math.max(a.y, b.y))));
  const width = x1 - x0;
  const height = y1 - y0;
  if (width < 4 || height < 4) return null;
  return { x: x0, y: y0, width, height };
}

export function resolveTokenColor(token: MarkupColorToken, el?: Element | null): string {
  const entry = TOKEN_CSS_VAR[token];
  if (typeof window !== "undefined" && typeof getComputedStyle === "function") {
    const target = el ?? document.documentElement;
    const resolved = getComputedStyle(target).getPropertyValue(entry.cssVar).trim();
    if (resolved) return resolved;
  }
  return entry.fallback;
}

/**
 * Draws an arrow head with its tip at `tip`. `angle` is the direction of travel into the tip,
 * and the wings point back along it.
 */
function drawArrowHead(
  ctx: CanvasRenderingContext2D,
  tip: Point,
  angle: number,
  headLen: number,
): void {
  ctx.beginPath();
  ctx.moveTo(tip.x, tip.y);
  ctx.lineTo(
    tip.x - headLen * Math.cos(angle - Math.PI / 6),
    tip.y - headLen * Math.sin(angle - Math.PI / 6),
  );
  ctx.lineTo(
    tip.x - headLen * Math.cos(angle + Math.PI / 6),
    tip.y - headLen * Math.sin(angle + Math.PI / 6),
  );
  ctx.closePath();
  ctx.fill();
}

/** Strokes an open polyline with round caps and joins. Needs at least two points. */
function strokePolyline(
  ctx: CanvasRenderingContext2D,
  points: readonly Point[],
  color: string,
  width: number,
  alpha: number,
): void {
  const first = points[0];
  if (!first || points.length < 2) return;
  ctx.strokeStyle = color;
  ctx.globalAlpha = alpha;
  ctx.lineWidth = width;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(first.x, first.y);
  for (let i = 1; i < points.length; i += 1) {
    const pt = points[i];
    if (pt) ctx.lineTo(pt.x, pt.y);
  }
  ctx.stroke();
}

export function drawShape(
  ctx: CanvasRenderingContext2D,
  shape: MarkupShape,
  resolveColor: (token: MarkupColorToken) => string,
): void {
  const color = resolveColor(shape.color);
  ctx.save();
  if (shape.kind === "rect") {
    ctx.strokeStyle = color;
    ctx.lineWidth = shape.strokeWidth;
    ctx.lineJoin = "round";
    ctx.strokeRect(shape.x, shape.y, shape.width, shape.height);
  } else if (shape.kind === "ellipse") {
    const rx = Math.abs(shape.width) / 2;
    const ry = Math.abs(shape.height) / 2;
    if (rx >= 1 || ry >= 1) {
      ctx.strokeStyle = color;
      ctx.lineWidth = shape.strokeWidth;
      ctx.beginPath();
      ctx.ellipse(shape.x + shape.width / 2, shape.y + shape.height / 2, rx, ry, 0, 0, Math.PI * 2);
      ctx.stroke();
    }
  } else if (shape.kind === "arrow") {
    ctx.strokeStyle = color;
    ctx.fillStyle = color;
    ctx.lineWidth = shape.width;
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(shape.from.x, shape.from.y);
    ctx.lineTo(shape.to.x, shape.to.y);
    ctx.stroke();

    const head = shape.head ?? "end";
    const angle = Math.atan2(shape.to.y - shape.from.y, shape.to.x - shape.from.x);
    const headLen = Math.max(12, shape.width * 4);
    if (head === "end" || head === "both") {
      drawArrowHead(ctx, shape.to, angle, headLen);
    }
    if (head === "both") {
      drawArrowHead(ctx, shape.from, angle + Math.PI, headLen);
    }
  } else if (shape.kind === "pen") {
    strokePolyline(ctx, shape.points, color, shape.width, 1);
  } else if (shape.kind === "highlighter") {
    strokePolyline(ctx, shape.points, color, shape.width, shape.opacity ?? 0.35);
  } else if (shape.kind === "text") {
    const trimmed = shape.text.trim();
    if (trimmed) {
      ctx.fillStyle = color;
      ctx.font = `600 ${shape.fontSize}px system-ui, -apple-system, sans-serif`;
      ctx.textBaseline = "top";
      ctx.fillText(trimmed, shape.x, shape.y);
    }
  }
  ctx.restore();
}

export function renderAnnotatedCanvas(
  image: HTMLImageElement,
  shapes: readonly MarkupShape[],
  resolveColor: (token: MarkupColorToken) => string,
): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = image.naturalWidth || image.width;
  canvas.height = image.naturalHeight || image.height;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    for (const shape of shapes) {
      drawShape(ctx, shape, resolveColor);
    }
  }
  return canvas;
}

export function cropImageToDataUrl(image: HTMLImageElement, box: CropBox): string {
  const canvas = document.createElement("canvas");
  canvas.width = box.width;
  canvas.height = box.height;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    ctx.drawImage(image, box.x, box.y, box.width, box.height, 0, 0, box.width, box.height);
  }
  return canvas.toDataURL("image/png");
}
