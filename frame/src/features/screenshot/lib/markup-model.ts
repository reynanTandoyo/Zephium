export type MarkupTool = "arrow" | "rect" | "text" | "highlighter";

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
  | { kind: "arrow"; from: Point; to: Point; color: MarkupColorToken; width: number }
  | {
      kind: "rect";
      x: number;
      y: number;
      width: number;
      height: number;
      color: MarkupColorToken;
      strokeWidth: number;
    }
  | { kind: "highlighter"; points: Point[]; color: MarkupColorToken; width: number }
  | { kind: "text"; x: number; y: number; text: string; color: MarkupColorToken; fontSize: number };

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
  } else if (shape.kind === "arrow") {
    ctx.strokeStyle = color;
    ctx.fillStyle = color;
    ctx.lineWidth = shape.width;
    ctx.lineCap = "round";
    ctx.beginPath();
    ctx.moveTo(shape.from.x, shape.from.y);
    ctx.lineTo(shape.to.x, shape.to.y);
    ctx.stroke();

    const angle = Math.atan2(shape.to.y - shape.from.y, shape.to.x - shape.from.x);
    const headLen = Math.max(12, shape.width * 4);
    ctx.beginPath();
    ctx.moveTo(shape.to.x, shape.to.y);
    ctx.lineTo(
      shape.to.x - headLen * Math.cos(angle - Math.PI / 6),
      shape.to.y - headLen * Math.sin(angle - Math.PI / 6),
    );
    ctx.lineTo(
      shape.to.x - headLen * Math.cos(angle + Math.PI / 6),
      shape.to.y - headLen * Math.sin(angle + Math.PI / 6),
    );
    ctx.closePath();
    ctx.fill();
  } else if (shape.kind === "highlighter") {
    const first = shape.points[0];
    if (first && shape.points.length >= 2) {
      ctx.strokeStyle = color;
      ctx.globalAlpha = 0.35;
      ctx.lineWidth = shape.width;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.beginPath();
      ctx.moveTo(first.x, first.y);
      for (let i = 1; i < shape.points.length; i += 1) {
        const pt = shape.points[i];
        if (pt) ctx.lineTo(pt.x, pt.y);
      }
      ctx.stroke();
    }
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
