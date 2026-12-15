import { describe, expect, it } from "vitest";
import type { MarkupShape } from "../lib/markup-model";
import {
  MAX_MARKUP_SHAPES,
  canRedo,
  canUndo,
  emptyHistory,
  pushShape,
  redoShape,
  undoShape,
  type MarkupHistory,
} from "../lib/markup-history";

function rect(n: number): MarkupShape {
  return { kind: "rect", x: n, y: 0, width: 5, height: 5, color: "danger", strokeWidth: 4 };
}

function frozenHistory(shapes: MarkupShape[], undone: MarkupShape[]): MarkupHistory {
  return Object.freeze({
    shapes: Object.freeze([...shapes]),
    undone: Object.freeze([...undone]),
  });
}

describe("markup-history", () => {
  it("undoes and redoes shapes in order", () => {
    let history = emptyHistory();
    history = pushShape(history, rect(1));
    history = pushShape(history, rect(2));
    expect(history.shapes).toEqual([rect(1), rect(2)]);
    expect(canUndo(history)).toBe(true);
    expect(canRedo(history)).toBe(false);

    history = undoShape(history);
    expect(history.shapes).toEqual([rect(1)]);
    expect(history.undone).toEqual([rect(2)]);
    expect(canRedo(history)).toBe(true);

    history = undoShape(history);
    expect(history.shapes).toEqual([]);
    expect(history.undone).toEqual([rect(2), rect(1)]);
    expect(canUndo(history)).toBe(false);
    expect(canRedo(history)).toBe(true);

    history = redoShape(history);
    expect(history.shapes).toEqual([rect(1)]);
    expect(history.undone).toEqual([rect(2)]);
    expect(canUndo(history)).toBe(true);
    expect(canRedo(history)).toBe(true);

    history = redoShape(history);
    expect(history.shapes).toEqual([rect(1), rect(2)]);
    expect(history.undone).toEqual([]);
    expect(canRedo(history)).toBe(false);
  });

  it("clears redo when a new shape is pushed after an undo", () => {
    const undone = undoShape(pushShape(pushShape(emptyHistory(), rect(1)), rect(2)));
    expect(canRedo(undone)).toBe(true);

    const pushed = pushShape(undone, rect(3));
    expect(pushed.shapes).toEqual([rect(1), rect(3)]);
    expect(pushed.undone).toEqual([]);
    expect(canRedo(pushed)).toBe(false);
  });

  it("returns the same object when there is nothing to undo or redo", () => {
    const empty = emptyHistory();
    expect(undoShape(empty)).toBe(empty);
    expect(redoShape(empty)).toBe(empty);
    expect(canUndo(empty)).toBe(false);
    expect(canRedo(empty)).toBe(false);

    const withShape = pushShape(empty, rect(1));
    expect(redoShape(withShape)).toBe(withShape);
  });

  it("never mutates its inputs", () => {
    const base = frozenHistory([rect(1), rect(2)], []);
    const afterUndo = undoShape(base);
    const afterPush = pushShape(base, rect(3));
    expect(base).toEqual({ shapes: [rect(1), rect(2)], undone: [] });
    expect(afterUndo).toEqual({ shapes: [rect(1)], undone: [rect(2)] });
    expect(afterPush).toEqual({ shapes: [rect(1), rect(2), rect(3)], undone: [] });

    const frozenUndone = frozenHistory([rect(1)], [rect(2)]);
    const afterRedo = redoShape(frozenUndone);
    expect(frozenUndone).toEqual({ shapes: [rect(1)], undone: [rect(2)] });
    expect(afterRedo).toEqual({ shapes: [rect(1), rect(2)], undone: [] });
  });

  it("keeps only the newest MAX_MARKUP_SHAPES shapes", () => {
    let history = emptyHistory();
    for (let i = 0; i < MAX_MARKUP_SHAPES + 5; i += 1) {
      history = pushShape(history, rect(i));
    }
    expect(history.shapes).toHaveLength(MAX_MARKUP_SHAPES);
    expect(history.shapes[0]).toEqual(rect(5));
    expect(history.shapes[MAX_MARKUP_SHAPES - 1]).toEqual(rect(MAX_MARKUP_SHAPES + 4));
    expect(history.undone).toEqual([]);
  });
});
