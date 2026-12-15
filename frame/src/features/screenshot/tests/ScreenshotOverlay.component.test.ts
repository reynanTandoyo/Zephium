import { render } from "vitest-browser-svelte";
import { describe, expect, it, vi } from "vitest";
import { CAPTION_CONTROLS_WIDTH, CAPTION_HEIGHT } from "$shared/lib/caption";
import ScreenshotOverlay from "../components/ScreenshotOverlay.svelte";
import { createScreenshotStore } from "../index";

// 1x1 transparent PNG
const TINY_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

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
});
