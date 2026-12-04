import { describe, expect, it } from "vitest";
import { defaultDisplayName } from "..";

describe("defaultDisplayName", () => {
  it("turns dot-separated local parts into capitalised words", () => {
    expect(defaultDisplayName("reynan.tandoyo@gmail.com")).toBe("Reynan Tandoyo");
  });

  it("splits underscores and hyphens into separate words", () => {
    expect(defaultDisplayName("a_b@x.org")).toBe("A B");
    expect(defaultDisplayName("mary-jane@example.com")).toBe("Mary Jane");
  });

  it("drops everything after a plus tag", () => {
    expect(defaultDisplayName("name+tag@x.org")).toBe("Name");
    expect(defaultDisplayName("first.last+work.2026@x.org")).toBe("First Last");
  });

  it("returns empty string for empty or whitespace input", () => {
    expect(defaultDisplayName("")).toBe("");
    expect(defaultDisplayName("   ")).toBe("");
  });

  it("returns trimmed input when there is no valid local part", () => {
    expect(defaultDisplayName("not an address")).toBe("not an address");
    expect(defaultDisplayName("  @example.com  ")).toBe("@example.com");
  });

  it("falls back to the address when the local part yields no words", () => {
    expect(defaultDisplayName("+tag@x.org")).toBe("+tag@x.org");
    expect(defaultDisplayName("...___@x.org")).toBe("...___@x.org");
  });

  it("handles a very long local part without throwing", () => {
    const local = "a".repeat(300);
    expect(defaultDisplayName(`${local}@x.org`)).toBe(`A${"a".repeat(299)}`);
  });
});
