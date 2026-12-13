import { describe, expect, it } from "vitest";
import {
  fitWidth,
  MAX_ZOOM,
  MIN_ZOOM,
  pageInView,
  pageTops,
  parsePageInput,
  rotateClockwise,
  safeExternalUrl,
  zoomIn,
  zoomOut,
} from "../lib/pdf-view";

describe("the PDF reader's view arithmetic (T-812)", () => {
  it("steps zoom through fixed levels and stops at the ends", () => {
    expect(zoomIn(1)).toBe(1.1);
    expect(zoomOut(1)).toBe(0.9);
    expect(zoomIn(1.03)).toBe(1.1);
    expect(zoomOut(1.03)).toBe(1);
    expect(zoomIn(MAX_ZOOM)).toBe(MAX_ZOOM);
    expect(zoomOut(MIN_ZOOM)).toBe(MIN_ZOOM);
  });

  it("fits the widest page to the pane, within the zoom range", () => {
    expect(fitWidth(1224 + 24, 612, 12)).toBeCloseTo(2);
    expect(fitWidth(100_000, 612, 12)).toBe(MAX_ZOOM);
    expect(fitWidth(10, 612, 12)).toBe(MIN_ZOOM);
    expect(fitWidth(0, 612, 12)).toBe(1);
    expect(fitWidth(800, 0, 12)).toBe(1);
  });

  it("knows which page is in view from where the column is scrolled", () => {
    const tops = pageTops([100, 200, 100], 10);
    expect(tops).toEqual([10, 120, 330, 440]);
    expect(pageInView(tops, 0, 90)).toBe(1);
    expect(pageInView(tops, 100, 90)).toBe(2);
    expect(pageInView(tops, 320, 90)).toBe(3);
    expect(pageInView(tops, 10_000, 90)).toBe(3);
    expect(pageInView([10], 0, 90)).toBe(0);
  });

  it("takes a typed page only when it names one", () => {
    expect(parsePageInput(" 3 ", 5)).toBe(3);
    expect(parsePageInput("0", 5)).toBeNull();
    expect(parsePageInput("6", 5)).toBeNull();
    expect(parsePageInput("2a", 5)).toBeNull();
    expect(parsePageInput("", 5)).toBeNull();
    expect(parsePageInput("1e3", 5000)).toBeNull();
  });

  it("opens only web addresses from a PDF's links", () => {
    expect(safeExternalUrl("https://example.com/a?b")).toBe("https://example.com/a?b");
    expect(safeExternalUrl("http://example.com")).toBe("http://example.com/");
    expect(safeExternalUrl("javascript:alert(1)")).toBeNull();
    expect(safeExternalUrl("file:///C:/Windows/win.ini")).toBeNull();
    expect(safeExternalUrl("data:text/html,hi")).toBeNull();
    expect(safeExternalUrl("zephium://settings")).toBeNull();
    expect(safeExternalUrl("not a url")).toBeNull();
    expect(safeExternalUrl(42)).toBeNull();
    expect(safeExternalUrl(`https://example.com/${"a".repeat(9000)}`)).toBeNull();
  });

  it("turns the view a quarter at a time", () => {
    expect(rotateClockwise(0)).toBe(90);
    expect(rotateClockwise(270)).toBe(0);
  });
});
