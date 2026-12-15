// Fork (T-984): the shapes drawn on a screenshot and the ones undone, for Undo and Redo.
import type { MarkupShape } from "./markup-model";

export type MarkupHistory = {
  readonly shapes: readonly MarkupShape[];
  readonly undone: readonly MarkupShape[];
};

export const MAX_MARKUP_SHAPES = 500;

export function emptyHistory(): MarkupHistory {
  return { shapes: [], undone: [] };
}

export function pushShape(history: MarkupHistory, shape: MarkupShape): MarkupHistory {
  return { shapes: [...history.shapes, shape].slice(-MAX_MARKUP_SHAPES), undone: [] };
}

export function undoShape(history: MarkupHistory): MarkupHistory {
  if (history.shapes.length === 0) return history;
  const last = history.shapes[history.shapes.length - 1];
  if (last === undefined) return history;
  return {
    shapes: history.shapes.slice(0, -1),
    undone: [...history.undone, last],
  };
}

export function redoShape(history: MarkupHistory): MarkupHistory {
  if (history.undone.length === 0) return history;
  const last = history.undone[history.undone.length - 1];
  if (last === undefined) return history;
  return {
    shapes: [...history.shapes, last],
    undone: history.undone.slice(0, -1),
  };
}

export function canUndo(history: MarkupHistory): boolean {
  return history.shapes.length > 0;
}

export function canRedo(history: MarkupHistory): boolean {
  return history.undone.length > 0;
}
