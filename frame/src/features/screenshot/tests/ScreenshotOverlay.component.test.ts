import { render } from "vitest-browser-svelte";
import { describe, expect, it, vi } from "vitest";
import { CAPTION_CONTROLS_WIDTH, CAPTION_HEIGHT } from "$shared/lib/caption";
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

describe("ScreenshotOverlay", () => {
  it("renders chooser and dispatches selected capture mode", async () => {
    const store = createScreenshotStore();
    store.openChooser();
    const onCapture = vi.fn();
    const onSave = vi.fn().mockResolvedValue("saved");

    const screen = await render(ScreenshotOverlay, { props: { store, onCapture, onSave } });

    await screen.getByRole("button", { name: /visible/i }).click();
    expect(onCapture).toHaveBeenCalledWith("visible");
  });

  it("renders markup editor, keeps toolbar clear of Windows caption buttons, and supports escape", async () => {
    const store = createScreenshotStore();
    store.onCaptured({ mode: "visible", png_base64: TINY_PNG_BASE64, error: null });
    const onCapture = vi.fn();
    const onSave = vi.fn().mockResolvedValue("saved");

    const screen = await render(ScreenshotOverlay, { props: { store, onCapture, onSave } });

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
    const rectBtn = screen.getByRole("button", { name: /rectangle/i });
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
      props: { store, onCapture: vi.fn(), onSave: vi.fn().mockResolvedValue("saved") },
    });

    const toolbar = screen.getByRole("toolbar").element();
    expect(toolbar).toBeTruthy();

    const expectedNames = [
      "Arrow",
      "Rectangle",
      "Text",
      "Highlighter",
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
      props: { store, onCapture: vi.fn(), onSave: vi.fn().mockResolvedValue("saved") },
    });

    const strip = screen.getByRole("toolbar").element();
    const before = strip.getBoundingClientRect();

    const arrowBtn = screen.getByRole("button", { name: "Arrow", exact: true });
    const rectBtn = screen.getByRole("button", { name: "Rectangle", exact: true });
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
      props: { store, onCapture: vi.fn(), onSave: vi.fn().mockResolvedValue("saved") },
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

  it("the band keeps its size from region to editor", async () => {
    const store = createScreenshotStore();
    const png = makeSamplePngBase64();
    store.onCaptured({ mode: "region", png_base64: png, error: null });
    const screen = await render(ScreenshotOverlay, {
      props: { store, onCapture: vi.fn(), onSave: vi.fn().mockResolvedValue("saved") },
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
});
