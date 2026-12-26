import { render } from "vitest-browser-svelte";
import { describe, expect, it, vi } from "vitest";
import { CAPTION_CONTROLS_WIDTH, CAPTION_HEIGHT } from "$shared/lib/caption";
import { effectiveWidth } from "$session/sidebar-mode.svelte";
import ScreenshotOverlay from "../components/ScreenshotOverlay.svelte";
import { createScreenshotStore } from "../index";

// 1x1 transparent PNG
const TINY_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

function makeSamplePngBase64(): string {
  const c = document.createElement("canvas");
  c.width = 200;
  c.height = 100;
  c.getContext("2d")!.fillRect(0, 0, 200, 100);
  return c.toDataURL("image/png").split(",")[1]!;
}

/** Dispatches a pointer event on the canvas at a point given in image pixels. */
function pointerAt(
  canvas: HTMLCanvasElement,
  type: "pointerdown" | "pointermove" | "pointerup",
  x: number,
  y: number,
) {
  const rect = canvas.getBoundingClientRect();
  canvas.dispatchEvent(
    new PointerEvent(type, {
      button: 0,
      pointerId: 1,
      clientX: rect.left + (rect.width * x) / canvas.width,
      clientY: rect.top + (rect.height * y) / canvas.height,
      bubbles: true,
    }),
  );
}

function drag(canvas: HTMLCanvasElement, from: [number, number], to: [number, number]) {
  pointerAt(canvas, "pointerdown", from[0], from[1]);
  pointerAt(canvas, "pointermove", (from[0] + to[0]) / 2, (from[1] + to[1]) / 2);
  pointerAt(canvas, "pointermove", to[0], to[1]);
  pointerAt(canvas, "pointerup", to[0], to[1]);
}

/** Red channel and green channel of one canvas pixel. */
function redGreen(canvas: HTMLCanvasElement, x: number, y: number): [number, number] {
  const data = canvas.getContext("2d")!.getImageData(x, y, 1, 1).data;
  return [data[0]!, data[1]!];
}

async function renderEditor() {
  const store = createScreenshotStore();
  store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
  const screen = await render(ScreenshotOverlay, {
    props: { store, onSave: vi.fn().mockResolvedValue("saved") },
  });
  const canvas = screen.container.querySelector("canvas") as HTMLCanvasElement;
  await vi.waitFor(() => {
    expect(canvas.width).toBe(200);
    expect(canvas.height).toBe(100);
  });
  const strip = screen.getByRole("toolbar");
  const tool = (name: string) => strip.getByRole("button", { name, exact: true });
  return { store, screen, canvas, strip, tool };
}

describe("ScreenshotOverlay", () => {
  it("the selection bar shows Area as chosen and offers the visible page, the full page and Close", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "region", png_base64: makeSamplePngBase64(), error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    expect(screen.container.querySelector('[data-testid="screenshot-chooser"]')).toBeNull();
    const strip = screen.getByRole("toolbar");
    for (const name of ["Area", "Visible page", "Full page", "Close"]) {
      await expect.element(strip.getByRole("button", { name, exact: true })).toBeVisible();
    }
    const area = strip.getByRole("button", { name: "Area", exact: true });
    await expect.element(area).toHaveAttribute("aria-pressed", "true");
  });

  it("the hint stands over the page until a drag starts, which may start on it", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "region", png_base64: makeSamplePngBase64(), error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });
    const hint = screen.getByText("Drag to select an area. Press Esc to cancel.");
    await expect.element(hint).toBeVisible();
    expect(getComputedStyle(hint.element()).pointerEvents).toBe("none");
    const stage = screen.container.querySelector(".region-stage") as HTMLElement;
    stage.setPointerCapture = () => {};
    const at = stage.getBoundingClientRect();
    stage.dispatchEvent(
      new PointerEvent("pointerdown", {
        button: 0,
        pointerId: 1,
        clientX: at.left + at.width / 2,
        clientY: at.top + at.height / 2,
        bubbles: true,
      }),
    );
    await expect.element(hint).not.toBeInTheDocument();
  });

  it("a running capture can be cancelled from the strip above the page", async () => {
    const store = createScreenshotStore();
    store.beginCapture("full");
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });
    const pill = screen.getByTestId("screenshot-capturing");
    await expect.element(pill).toHaveTextContent("Capturing screenshot…");
    // Inside the sidebar's column, which the page never covers (T-1261).
    const box = pill.element().getBoundingClientRect();
    expect(box.left).toBeGreaterThanOrEqual(8);
    expect(box.right).toBeLessThanOrEqual(8 + effectiveWidth());
    await pill.getByRole("button", { name: "Close", exact: true }).click();
    expect(store.phase()).toBe("idle");
  });

  it("Visible page goes to the editor with the uncropped image", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "region", png_base64: makeSamplePngBase64(), error: null });
    const uncropped = store.dataUrl();
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    await screen.getByRole("button", { name: "Visible page", exact: true }).click();
    expect(store.phase()).toBe("editor");
    expect(store.dataUrl()).toBe(uncropped);
    await vi.waitFor(() => {
      expect(screen.container.querySelector('[data-testid="screenshot-editor"]')).toBeTruthy();
    });
  });

  it("Full page asks the registered handler for the full mode", async () => {
    const store = createScreenshotStore();
    const handler = vi.fn();
    store.onModeRequest(handler);
    store.onCaptured({ mode: "region", png_base64: makeSamplePngBase64(), error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    await screen.getByRole("button", { name: "Full page", exact: true }).click();
    expect(handler).toHaveBeenCalledExactlyOnceWith("full");
  });

  it("Escape closes the selection bar", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "region", png_base64: makeSamplePngBase64(), error: null });
    await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(store.phase()).toBe("idle");
  });

  it("renders markup editor, keeps toolbar clear of Windows caption buttons, and supports escape", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: TINY_PNG_BASE64, error: null });
    const onSave = vi.fn().mockResolvedValue("saved");

    const screen = await render(ScreenshotOverlay, { props: { store, onSave } });

    const editor = screen.getByTestId("screenshot-editor").element();
    expect(editor).toBeTruthy();

    // Assert no toolbar button intersects the top-right Windows caption area.
    const viewportWidth = window.innerWidth;
    const captionLeft = viewportWidth - CAPTION_CONTROLS_WIDTH;
    for (const btn of editor.querySelectorAll("button")) {
      const rect = btn.getBoundingClientRect();
      const overlapsCaption = rect.top < CAPTION_HEIGHT && rect.right > captionLeft;
      expect(overlapsCaption).toBe(false);
    }

    // Tool switching updates aria-pressed.
    const rectBtn = screen.getByRole("button", { name: /shape/i });
    await rectBtn.click();
    expect(rectBtn.element().getAttribute("aria-pressed")).toBe("true");

    // Undo starts disabled when there are no annotations.
    const undoBtn = screen.getByRole("button", { name: /undo/i }).element() as HTMLButtonElement;
    expect(undoBtn.disabled).toBe(true);

    // Escape closes the overlay.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(store.phase()).toBe("idle");
  });

  it("the toolbar is one strip of named icon buttons", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    const toolbar = screen.getByRole("toolbar").element();
    expect(toolbar).toBeTruthy();

    const expectedNames = [
      "Pen",
      "Arrow",
      "Shape",
      "Highlighter",
      "Text",
      "Red",
      "Blue",
      "Orange",
      "Green",
      "Black",
      "Undo",
      "Redo",
      "Copy",
      "Save…",
      "Close",
    ];
    for (const name of expectedNames) {
      const btn = screen.getByRole("button", { name, exact: true }).element();
      expect(toolbar.contains(btn)).toBe(true);
      expect(btn.textContent?.trim()).toBe("");
    }

    const undoBtn = screen
      .getByRole("button", { name: "Undo", exact: true })
      .element() as HTMLButtonElement;
    const redoBtn = screen
      .getByRole("button", { name: "Redo", exact: true })
      .element() as HTMLButtonElement;
    expect(undoBtn.disabled).toBe(true);
    expect(redoBtn.disabled).toBe(true);
  });

  it("choosing a tool or colour changes only its look", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    const strip = screen.getByRole("toolbar").element();
    const before = strip.getBoundingClientRect();

    const arrowBtn = screen.getByRole("button", { name: "Arrow", exact: true });
    const rectBtn = screen.getByRole("button", { name: "Shape", exact: true });
    const blueBtn = screen.getByRole("button", { name: "Blue", exact: true });

    await rectBtn.click();
    expect(rectBtn.element().getAttribute("aria-pressed")).toBe("true");
    expect(arrowBtn.element().getAttribute("aria-pressed")).not.toBe("true");

    await blueBtn.click();
    expect(blueBtn.element().getAttribute("aria-pressed")).toBe("true");

    const after = strip.getBoundingClientRect();
    expect(after.top).toBe(before.top);
    expect(after.left).toBe(before.left);
    expect(after.width).toBe(before.width);
    expect(after.height).toBe(before.height);
  });

  it("undo and redo follow the drawn text", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    const canvas = screen.container.querySelector("canvas") as HTMLCanvasElement;
    expect(canvas).toBeTruthy();
    await vi.waitFor(() => {
      expect(canvas.width).toBe(200);
      expect(canvas.height).toBe(100);
    });

    await screen.getByRole("button", { name: "Text", exact: true }).click();
    const rect = canvas.getBoundingClientRect();
    canvas.dispatchEvent(
      new PointerEvent("pointerdown", {
        button: 0,
        clientX: rect.left + rect.width / 2,
        clientY: rect.top + rect.height / 2,
        bubbles: true,
      }),
    );

    const input = screen.getByPlaceholder("Type annotation and press Enter");
    await input.fill("Hi");
    input.element().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));

    // Read the buttons afresh each time: the toolbar re-renders when the text box closes.
    const button = (name: string) =>
      screen.getByRole("button", { name, exact: true }).element() as HTMLButtonElement;

    await vi.waitFor(() => {
      expect(button("Undo").disabled).toBe(false);
      expect(button("Redo").disabled).toBe(true);
    });

    await screen.getByRole("button", { name: "Undo", exact: true }).click();
    await vi.waitFor(() => {
      expect(button("Undo").disabled).toBe(true);
      expect(button("Redo").disabled).toBe(false);
    });

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "y", ctrlKey: true }));
    await vi.waitFor(() => {
      expect(button("Undo").disabled).toBe(false);
      expect(button("Redo").disabled).toBe(true);
    });
  });

  it("the Text tool opens a focused box at the click point", async () => {
    const { screen, canvas, tool } = await renderEditor();

    await tool("Text").click();
    const rect = canvas.getBoundingClientRect();
    const clickX = rect.left + rect.width / 4;
    const clickY = rect.top + rect.height / 2;
    canvas.dispatchEvent(
      new PointerEvent("pointerdown", {
        button: 0,
        pointerId: 1,
        clientX: clickX,
        clientY: clickY,
        bubbles: true,
      }),
    );

    await expect.element(screen.getByRole("textbox")).toBeInTheDocument();
    const input = screen.getByRole("textbox").element() as HTMLInputElement;
    await vi.waitFor(() => {
      expect(document.activeElement).toBe(input);
    });
    const box = input.getBoundingClientRect();
    expect(Math.abs(box.left - clickX)).toBeLessThan(2);
    expect(Math.abs(box.top - clickY)).toBeLessThan(2);
  });

  it("Escape on a new text box cancels only that box and keeps the editor open", async () => {
    const { store, screen, canvas, tool } = await renderEditor();

    await tool("Text").click();
    pointerAt(canvas, "pointerdown", 60, 40);
    await expect.element(screen.getByRole("textbox")).toBeInTheDocument();
    const input = screen.getByRole("textbox").element() as HTMLInputElement;
    await vi.waitFor(() => {
      expect(document.activeElement).toBe(input);
    });

    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await vi.waitFor(() => {
      expect(screen.container.querySelector("input")).toBeNull();
    });
    expect(store.phase()).toBe("editor");
    expect(screen.getByTestId("screenshot-editor").element()).toBeTruthy();
    expect((tool("Undo").element() as HTMLButtonElement).disabled).toBe(true);
  });

  it("clicking another tool places the typed text, and an empty box places nothing", async () => {
    const { screen, canvas, tool } = await renderEditor();

    await tool("Text").click();
    pointerAt(canvas, "pointerdown", 60, 40);
    await screen.getByRole("textbox").fill("Hi");
    await tool("Pen").click();
    await vi.waitFor(() => {
      expect(screen.container.querySelector("input")).toBeNull();
      expect((tool("Undo").element() as HTMLButtonElement).disabled).toBe(false);
    });

    await tool("Text").click();
    pointerAt(canvas, "pointerdown", 100, 40);
    await tool("Pen").click();
    await vi.waitFor(() => {
      expect(screen.container.querySelector("input")).toBeNull();
    });
    // The empty box added no step: one undo removes "Hi" and leaves nothing to undo.
    await tool("Undo").click();
    expect((tool("Undo").element() as HTMLButtonElement).disabled).toBe(true);
  });

  it("the band keeps its size from region to editor", async () => {
    const store = createScreenshotStore();
    const png = makeSamplePngBase64();
    store.onCaptured({ mode: "region", png_base64: png, error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onSave: vi.fn().mockResolvedValue("saved") },
    });

    const regionBand = screen.container.querySelector(".toolbar") as HTMLElement;
    expect(regionBand).toBeTruthy();
    const before = regionBand.getBoundingClientRect();

    store.applyRegionCrop(`data:image/png;base64,${png}`);
    await vi.waitFor(() => {
      expect(screen.container.querySelector('[data-testid="screenshot-editor"]')).toBeTruthy();
    });

    const editorBand = screen.container.querySelector(".toolbar") as HTMLElement;
    const after = editorBand.getBoundingClientRect();
    expect(after.height).toBe(before.height);
    expect(after.top).toBe(before.top);
  });

  it("clicking the selected tool again opens its flyout, and Double arrow changes the icon and the drawing", async () => {
    const { screen, canvas, tool } = await renderEditor();

    // Arrow starts selected: select another tool first, then Arrow, then Arrow again.
    await tool("Shape").click();
    await tool("Arrow").click();
    expect(screen.container.querySelector('[data-testid="screenshot-tool-options"]')).toBeNull();
    const iconBefore = tool("Arrow").element().innerHTML;

    await tool("Arrow").click();
    const flyout = screen.getByRole("group", { name: "Options for Arrow" });
    await vi.waitFor(() => {
      expect(flyout.element().matches(":popover-open")).toBe(true);
    });
    await flyout.getByRole("button", { name: "Double arrow", exact: true }).click();

    expect(
      flyout
        .getByRole("button", { name: "Double arrow", exact: true })
        .element()
        .getAttribute("aria-pressed"),
    ).toBe("true");
    expect(tool("Arrow").element().innerHTML).not.toBe(iconBefore);

    // Starting to draw closes the flyout.
    drag(canvas, [20, 50], [150, 50]);
    await vi.waitFor(() => {
      expect(screen.container.querySelector('[data-testid="screenshot-tool-options"]')).toBeNull();
      expect((tool("Undo").element() as HTMLButtonElement).disabled).toBe(false);
    });

    // The wing of a head at the start of the line is only there for a double arrow.
    await vi.waitFor(() => {
      expect(redGreen(canvas, 30, 46)[0]).toBeGreaterThan(120);
    });
  });

  it("Ellipse in the Shape flyout draws an ellipse instead of a rectangle", async () => {
    const { screen, canvas, tool } = await renderEditor();

    await tool("Shape").click();
    await tool("Shape").click();
    const flyout = screen.getByRole("group", { name: "Options for Shape" });
    await flyout.getByRole("button", { name: "Ellipse", exact: true }).click();

    drag(canvas, [20, 10], [180, 90]);
    await vi.waitFor(() => {
      // Top of the ellipse is on the stroke; the corner of its box is not.
      expect(redGreen(canvas, 100, 10)[0]).toBeGreaterThan(120);
    });
    expect(redGreen(canvas, 21, 11)[0]).toBeLessThan(40);
  });

  it("the Rectangle form of the Shape tool draws the box corner", async () => {
    const { canvas, tool } = await renderEditor();

    await tool("Shape").click();
    drag(canvas, [20, 10], [180, 90]);
    await vi.waitFor(() => {
      expect(redGreen(canvas, 21, 11)[0]).toBeGreaterThan(120);
    });
  });

  it("the Pen draws a freehand line and a click without a drag draws nothing", async () => {
    const { canvas, tool } = await renderEditor();

    await tool("Pen").click();
    pointerAt(canvas, "pointerdown", 50, 50);
    pointerAt(canvas, "pointerup", 50, 50);
    expect((tool("Undo").element() as HTMLButtonElement).disabled).toBe(true);

    pointerAt(canvas, "pointerdown", 20, 80);
    pointerAt(canvas, "pointermove", 100, 80);
    pointerAt(canvas, "pointermove", 180, 80);
    pointerAt(canvas, "pointerup", 180, 80);
    await vi.waitFor(() => {
      expect((tool("Undo").element() as HTMLButtonElement).disabled).toBe(false);
      expect(redGreen(canvas, 100, 80)[0]).toBeGreaterThan(120);
    });
  });

  it("the Highlighter flyout offers thickness and strength", async () => {
    const { screen, tool } = await renderEditor();

    await tool("Highlighter").click();
    await tool("Highlighter").click();
    const flyout = screen.getByRole("group", { name: "Options for Highlighter" });
    for (const name of ["Thin", "Thick", "Light", "Strong"]) {
      await vi.waitFor(() => {
        expect(flyout.getByRole("button", { name, exact: true }).element()).toBeTruthy();
      });
    }
    const strong = flyout.getByRole("button", { name: "Strong", exact: true });
    await strong.click();
    expect(strong.element().getAttribute("aria-pressed")).toBe("true");
    const medium = flyout.getByRole("button", { name: "Medium", exact: true }).first();
    expect(medium.element().getAttribute("aria-pressed")).toBe("true");
  });

  it("opening the flyout leaves the toolbar strip where it is", async () => {
    const { screen, strip, tool } = await renderEditor();

    const before = strip.element().getBoundingClientRect();
    await tool("Highlighter").click();
    await tool("Highlighter").click();
    await vi.waitFor(() => {
      const flyout = screen.getByRole("group", { name: "Options for Highlighter" });
      expect(flyout.element().matches(":popover-open")).toBe(true);
    });
    const after = strip.element().getBoundingClientRect();
    expect(after.top).toBe(before.top);
    expect(after.left).toBe(before.left);
    expect(after.width).toBe(before.width);
    expect(after.height).toBe(before.height);
  });

  it("Escape closes the flyout first and the editor on the next press", async () => {
    const { store, screen, tool } = await renderEditor();

    await tool("Shape").click();
    await tool("Shape").click();
    const selector = '[data-testid="screenshot-tool-options"]';
    await vi.waitFor(() => {
      expect(screen.container.querySelector(selector)).toBeTruthy();
    });

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await vi.waitFor(() => {
      expect(screen.container.querySelector(selector)).toBeNull();
    });
    expect(store.phase()).toBe("editor");

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(store.phase()).toBe("idle");
  });

  it("Save that never answers does not keep Save disabled in the next editor", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    // The first call never settles, like a save dialog that never shows.
    const onSave = vi
      .fn()
      .mockReturnValueOnce(new Promise(() => {}))
      .mockResolvedValue("cancelled");
    const screen = await render(ScreenshotOverlay, { props: { store, onSave } });
    const save = () =>
      screen.getByRole("button", { name: "Save…", exact: true }).element() as HTMLButtonElement;

    await vi.waitFor(() => {
      expect(screen.container.querySelector("canvas")?.width).toBe(200);
    });
    save().click();
    await vi.waitFor(() => {
      expect(save().disabled).toBe(true);
    });
    expect(onSave).toHaveBeenCalledTimes(1);

    // Closing the editor and capturing again starts a fresh session.
    store.close();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    await vi.waitFor(() => {
      expect(screen.container.querySelector("canvas")?.width).toBe(200);
      expect(save().disabled).toBe(false);
    });
    save().click();
    await vi.waitFor(() => {
      expect(onSave).toHaveBeenCalledTimes(2);
    });
  });

  it("a late answer from an earlier editor does not close the new one", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    let answer: (outcome: string) => void = () => {};
    const onSave = vi.fn().mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve;
      }),
    );
    const onNotice = vi.fn();
    const screen = await render(ScreenshotOverlay, { props: { store, onSave, onNotice } });
    await vi.waitFor(() => {
      expect(screen.container.querySelector("canvas")?.width).toBe(200);
    });
    (screen.getByRole("button", { name: "Save…", exact: true }).element() as HTMLElement).click();
    await vi.waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

    store.close();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    await vi.waitFor(() => {
      expect(screen.container.querySelector("canvas")?.width).toBe(200);
    });

    answer("saved");
    await Promise.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(store.phase()).toBe("editor");
    expect(onNotice).not.toHaveBeenCalled();
  });

  it("a cancelled Save keeps the editor open with Save enabled, a saved one closes it", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: makeSamplePngBase64(), error: null });
    const onSave = vi.fn().mockResolvedValueOnce("cancelled").mockResolvedValueOnce("saved");
    const onNotice = vi.fn();
    const screen = await render(ScreenshotOverlay, { props: { store, onSave, onNotice } });
    const save = () =>
      screen.getByRole("button", { name: "Save…", exact: true }).element() as HTMLButtonElement;
    await vi.waitFor(() => {
      expect(screen.container.querySelector("canvas")?.width).toBe(200);
    });

    save().click();
    await vi.waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(save().disabled).toBe(false));
    expect(store.phase()).toBe("editor");
    expect(onNotice).not.toHaveBeenCalled();

    save().click();
    await vi.waitFor(() => expect(store.phase()).toBe("idle"));
    expect(onNotice).toHaveBeenCalledTimes(1);
  });
});
