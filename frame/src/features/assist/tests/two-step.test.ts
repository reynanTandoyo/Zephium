import { afterEach, describe, expect, it, vi } from "vitest";
import { TwoStep } from "../lib/two-step.svelte";

// T-792: the arm-then-act delete both chat lists share.

type Listener = (event: unknown) => void;

/** A document stand-in that records its listeners, so the test can fire them. */
function stubDocument() {
  const listeners = new Map<string, Set<Listener>>();
  vi.stubGlobal("document", {
    addEventListener: (type: string, listener: Listener) => {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type)!.add(listener);
    },
    removeEventListener: (type: string, listener: Listener) => {
      listeners.get(type)?.delete(listener);
    },
  });
  class FakeElement {
    constructor(readonly inside: boolean) {}
    closest() {
      return this.inside ? this : null;
    }
  }
  vi.stubGlobal("Element", FakeElement);
  const fire = (type: string, event: unknown) => {
    for (const listener of listeners.get(type) ?? []) listener(event);
  };
  const count = () => [...listeners.values()].reduce((sum, set) => sum + set.size, 0);
  return { fire, count, inside: new FakeElement(true), outside: new FakeElement(false) };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("two-step delete", () => {
  it("arms on the first press and acts on the second press of the same row", () => {
    const step = new TwoStep(".row[data-armed]");
    expect(step.press("a")).toBe(false);
    expect(step.armed).toBe("a");
    expect(step.press("a")).toBe(true);
    expect(step.armed).toBeNull();
  });

  it("moves the arm to another row rather than acting on it", () => {
    const step = new TwoStep(".row[data-armed]");
    step.press("a");
    expect(step.press("b")).toBe(false);
    expect(step.armed).toBe("b");
    step.disarm();
    expect(step.armed).toBeNull();
    expect(step.press("b")).toBe(false);
  });

  it("listens only while armed and backs out on Escape, which goes no further", () => {
    const doc = stubDocument();
    const step = new TwoStep(".row[data-armed]");
    expect(step.watch()).toBeUndefined();
    expect(doc.count()).toBe(0);
    step.press("a");
    const stop = step.watch()!;
    expect(doc.count()).toBe(3);
    const ignored = {
      key: "Enter",
      isComposing: false,
      stopPropagation: vi.fn(),
      preventDefault: vi.fn(),
    };
    doc.fire("keydown", ignored);
    expect(step.armed).toBe("a");
    const composing = {
      key: "Escape",
      isComposing: true,
      stopPropagation: vi.fn(),
      preventDefault: vi.fn(),
    };
    doc.fire("keydown", composing);
    expect(step.armed).toBe("a");
    const escape = {
      key: "Escape",
      isComposing: false,
      stopPropagation: vi.fn(),
      preventDefault: vi.fn(),
    };
    doc.fire("keydown", escape);
    expect(step.armed).toBeNull();
    expect(escape.stopPropagation).toHaveBeenCalled();
    expect(escape.preventDefault).toHaveBeenCalled();
    stop();
    expect(doc.count()).toBe(0);
  });

  it("backs out when a press or focus lands outside the armed row, not inside it", () => {
    const doc = stubDocument();
    const step = new TwoStep(".row[data-armed]");
    step.press("a");
    const stop = step.watch()!;
    doc.fire("pointerdown", { target: doc.inside });
    expect(step.armed).toBe("a");
    doc.fire("focusin", { target: doc.outside });
    expect(step.armed).toBeNull();
    stop();
    step.press("a");
    const again = step.watch()!;
    // A target that is no element at all (the window, a text node) is outside.
    doc.fire("pointerdown", { target: null });
    expect(step.armed).toBeNull();
    again();
  });
});
