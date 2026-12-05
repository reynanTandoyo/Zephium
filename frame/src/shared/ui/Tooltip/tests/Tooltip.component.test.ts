import "$styles/global.css";
import { afterEach, expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { hideTooltip, tooltip } from "../index";

function rect(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.x, y: r.y, width: r.width, height: r.height };
}

function mountButtons(
  label: string,
  keys?: string | string[],
  alignRight = false,
): {
  host: HTMLDivElement;
  anchor: HTMLButtonElement;
  sibling: HTMLButtonElement;
  cleanup: () => void;
} {
  const host = document.createElement("div");
  Object.assign(host.style, {
    display: "flex",
    justifyContent: alignRight ? "flex-end" : "flex-start",
    gap: "8px",
    padding: "16px",
  });
  const anchor = document.createElement("button");
  anchor.type = "button";
  anchor.textContent = "Act";
  const sibling = document.createElement("button");
  sibling.type = "button";
  sibling.textContent = "Sibling";
  host.append(anchor, sibling);
  document.body.append(host);
  const action = tooltip(anchor, { label, keys });
  return {
    host,
    anchor,
    sibling,
    cleanup() {
      action.destroy();
      host.remove();
    },
  };
}

afterEach(async () => {
  vi.useRealTimers();
  hideTooltip();
  delete document.documentElement.dataset.theme;
  await page.viewport(1024, 768);
});

test("shows after 400ms (not before 300ms), renders shortcut chip, hides on Escape/leave, and never shifts layout", () => {
  vi.useFakeTimers();
  const { anchor, sibling, cleanup } = mountButtons("Reply all", "R");
  try {
    const anchorBefore = rect(anchor);
    const siblingBefore = rect(sibling);

    anchor.dispatchEvent(
      new PointerEvent("pointerenter", { pointerType: "mouse", bubbles: false }),
    );
    vi.advanceTimersByTime(300);
    const tip = document.querySelector('[role="tooltip"]') as HTMLElement | null;
    expect(tip === null || tip.hidden).toBe(true);

    vi.advanceTimersByTime(110);
    const visibleTip = document.querySelector('[role="tooltip"]') as HTMLElement;
    expect(visibleTip).not.toBeNull();
    expect(visibleTip.hidden).toBe(false);
    expect(visibleTip.textContent).toContain("Reply all");
    expect(visibleTip.querySelector("kbd")?.textContent).toBe("R");

    // Stable frame: anchor and sibling rects are unchanged.
    expect(rect(anchor)).toEqual(anchorBefore);
    expect(rect(sibling)).toEqual(siblingBefore);

    // Escape closes the tooltip and stops propagation while showing.
    const leaked = vi.fn();
    window.addEventListener("keydown", leaked);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(visibleTip.hidden).toBe(true);
    expect(leaked).not.toHaveBeenCalled();

    // Once hidden, Escape propagates normally.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(leaked).toHaveBeenCalledTimes(1);
    window.removeEventListener("keydown", leaked);

    // Pointer leave hides it as well.
    anchor.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
    vi.advanceTimersByTime(450);
    expect(visibleTip.hidden).toBe(false);
    anchor.dispatchEvent(new PointerEvent("pointerleave", { pointerType: "mouse" }));
    expect(visibleTip.hidden).toBe(true);
  } finally {
    cleanup();
  }
});

test("shows on keyboard focus-visible and hides on blur", async () => {
  const { anchor, cleanup } = mountButtons("Archive", ["E"]);
  try {
    await userEvent.tab();
    expect(document.activeElement).toBe(anchor);
    await vi.waitFor(
      () => {
        const tip = document.querySelector('[role="tooltip"]') as HTMLElement | null;
        expect(tip?.hidden).toBe(false);
        expect(tip?.textContent).toContain("Archive");
      },
      { timeout: 1000 },
    );

    await userEvent.tab();
    const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
    expect(tip.hidden).toBe(true);
  } finally {
    cleanup();
  }
});

test("clamps inside a 300px wide viewport near the right edge", async () => {
  await page.viewport(300, 400);
  vi.useFakeTimers();
  const { anchor, cleanup } = mountButtons("Move selected messages to folder", "V", true);
  try {
    anchor.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
    vi.advanceTimersByTime(450);
    const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
    expect(tip.hidden).toBe(false);
    const tipRect = rect(tip);
    expect(tipRect.x).toBeGreaterThanOrEqual(8);
    expect(tipRect.x + tipRect.width).toBeLessThanOrEqual(300 - 8 + 1);
  } finally {
    cleanup();
  }
});

for (const theme of ["dark", "light"] as const) {
  for (const [locale, longLabel] of [
    [
      "de",
      "Alle ausgewählten Nachrichten dauerhaft in den Papierkorb verschieben und als gelesen markieren",
    ],
    [
      "ru",
      "Переместить все выбранные сообщения в архив и отметить их как прочитанные в текущей папке",
    ],
  ] as const) {
    test(`wraps long ${locale} label within 280px in ${theme} theme without shifting neighbours`, () => {
      document.documentElement.dataset.theme = theme;
      vi.useFakeTimers();
      const { anchor, sibling, cleanup } = mountButtons(longLabel, "Shift+Del");
      try {
        const anchorBefore = rect(anchor);
        const siblingBefore = rect(sibling);
        anchor.dispatchEvent(new PointerEvent("pointerenter", { pointerType: "mouse" }));
        vi.advanceTimersByTime(450);
        const tip = document.querySelector('[role="tooltip"]') as HTMLElement;
        expect(tip.hidden).toBe(false);
        expect(rect(tip).width).toBeLessThanOrEqual(280);
        expect(rect(anchor)).toEqual(anchorBefore);
        expect(rect(sibling)).toEqual(siblingBefore);
      } finally {
        cleanup();
      }
    });
  }
}
