import { describe, expect, it } from "vitest";
import { CodeIcon, Globe02Icon, Pdf01Icon, PuzzleIcon } from "@hugeicons/core-free-icons";
import { tabFallbackIcon } from "../lib/tab-icon";

describe("a tab's icon while it has none of its own", () => {
  it("is a puzzle piece for an extension's own page, not a site's globe (T-778)", () => {
    expect(
      tabFallbackIcon(
        "web",
        "chrome-extension://nngceckbapebfimnlniiiahkandclblb/popup/index.html",
      ),
    ).toBe(PuzzleIcon);
    expect(tabFallbackIcon("extension_owned", null)).toBe(PuzzleIcon);
    expect(tabFallbackIcon("extensions")).toBe(PuzzleIcon);
  });

  it("stays a globe for a web page, whatever its address says, and code for source", () => {
    expect(tabFallbackIcon("web", "https://example.com/")).toBe(Globe02Icon);
    expect(tabFallbackIcon("web", "https://example.com/?chrome-extension:")).toBe(Globe02Icon);
    expect(tabFallbackIcon("web", null)).toBe(Globe02Icon);
    expect(tabFallbackIcon(undefined)).toBe(Globe02Icon);
    expect(tabFallbackIcon("source", "view-source:https://example.com/")).toBe(CodeIcon);
  });

  it("is a PDF page for a PDF opened from this computer (T-815)", () => {
    expect(tabFallbackIcon("pdf", null)).toBe(Pdf01Icon);
  });
});
