import { describe, expect, it } from "vitest";
import { findInPage, MAX_PAGE_MATCHES, matchOrdinal, stepMatch } from "../lib/pdf-search";

describe("finding text in a PDF (T-814)", () => {
  it("finds every match on a page, ignoring case, by piece and offset", () => {
    const items = [{ str: "The quick fox" }, { str: "jumps over the dog" }];
    expect(findInPage(items, "THE")).toEqual([
      { start: { item: 0, offset: 0 }, end: { item: 0, offset: 3 } },
      { start: { item: 1, offset: 11 }, end: { item: 1, offset: 14 } },
    ]);
  });

  it("reads a line break between pieces as a space", () => {
    const items = [{ str: "quick", hasEOL: true }, { str: "fox" }];
    expect(findInPage(items, "quick fox")).toEqual([
      { start: { item: 0, offset: 0 }, end: { item: 1, offset: 3 } },
    ]);
    expect(findInPage(items, "quickfox")).toEqual([]);
  });

  it("matches across pieces that split a word", () => {
    expect(findInPage([{ str: "Zeph" }, { str: "ium" }], "zephium")).toEqual([
      { start: { item: 0, offset: 0 }, end: { item: 1, offset: 3 } },
    ]);
  });

  it("finds nothing for an empty query or an empty page", () => {
    expect(findInPage([{ str: "text" }], "   ")).toEqual([]);
    expect(findInPage([], "text")).toEqual([]);
  });

  it("stops counting on a page at its cap", () => {
    const items = [{ str: "a".repeat(MAX_PAGE_MATCHES + 50) }];
    expect(findInPage(items, "a")).toHaveLength(MAX_PAGE_MATCHES);
  });

  it("steps through matches across pages and wraps around", () => {
    const counts = [2, 0, 1];
    expect(stepMatch(counts, null, true)).toEqual({ page: 0, index: 0 });
    expect(stepMatch(counts, null, true, 1)).toEqual({ page: 2, index: 0 });
    expect(stepMatch(counts, null, false, 1)).toEqual({ page: 0, index: 1 });
    expect(stepMatch(counts, { page: 0, index: 0 }, true)).toEqual({ page: 0, index: 1 });
    expect(stepMatch(counts, { page: 0, index: 1 }, true)).toEqual({ page: 2, index: 0 });
    expect(stepMatch(counts, { page: 2, index: 0 }, true)).toEqual({ page: 0, index: 0 });
    expect(stepMatch(counts, { page: 0, index: 0 }, false)).toEqual({ page: 2, index: 0 });
    expect(stepMatch([0, 0], null, true)).toBeNull();
  });

  it("numbers a match among all of them", () => {
    expect(matchOrdinal([2, 0, 3], { page: 0, index: 0 })).toBe(1);
    expect(matchOrdinal([2, 0, 3], { page: 2, index: 1 })).toBe(4);
  });
});
