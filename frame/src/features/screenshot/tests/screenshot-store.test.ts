import { beforeEach, expect, it, vi } from "vitest";

const modal = vi.hoisted(() => ({ held: 0, holds: 0 }));
vi.mock("$domain/surface", () => ({
  holdChromeModal: () => {
    modal.held += 1;
    modal.holds += 1;
    let once = true;
    return () => {
      if (once) modal.held -= 1;
      once = false;
    };
  },
}));

const { createScreenshotStore } = await import("../lib/screenshot-store.svelte");

beforeEach(() => {
  modal.held = 0;
  modal.holds = 0;
});

it("goes from idle to capturing to the region picker with no chooser, and lets the page back for the capture", () => {
  const store = createScreenshotStore();
  expect(store.phase()).toBe("idle");
  store.beginCapture("region");
  expect(store.phase()).toBe("capturing");
  expect(modal.held).toBe(0);
  store.onCaptured({ mode: "region", png_base64: "AAAA", error: null });
  expect(store.phase()).toBe("region");
  expect(modal.held).toBe(1);
  store.close();
  expect(modal.held).toBe(0);
});

it("a visible capture goes straight to the editor", () => {
  const store = createScreenshotStore();
  store.beginCapture("visible");
  store.onCaptured({ mode: "visible", png_base64: "AAAA", error: null });
  expect(store.phase()).toBe("editor");
  expect(modal.held).toBe(1);
  store.close();
  expect(modal.held).toBe(0);
});

it("requestMode calls the handler the app registered, and does nothing without one", () => {
  const store = createScreenshotStore();
  expect(() => store.requestMode("full")).not.toThrow();
  const handler = vi.fn();
  store.onModeRequest(handler);
  store.requestMode("full");
  expect(handler).toHaveBeenCalledExactlyOnceWith("full");
});

it("holds once from the region picker to the editor and lets go when a capture fails", () => {
  const store = createScreenshotStore();
  store.onCaptured({ mode: "region", png_base64: "AAAA", error: null });
  expect(store.phase()).toBe("region");
  store.applyRegionCrop("data:image/png;base64,BBBB");
  expect(store.phase()).toBe("editor");
  expect(modal.holds).toBe(1);
  store.close();
  store.beginCapture("full");
  store.onCaptured({ mode: "full", png_base64: null, error: "capture_failed" });
  expect(store.phase()).toBe("idle");
  expect(modal.held).toBe(0);
});
