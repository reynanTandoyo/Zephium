import { expect, test } from "vitest";
import { inkFor, safeColor } from "../color";

test("text on a solid event colour is dark on light colours and white on dark ones (T-977)", () => {
  // Light: yellow (Banana), white, a pale green.
  for (const light of ["#f6bf26", "#ffffff", "#c8e6c9"])
    expect(inkFor(light)).toBe("var(--gray-950)");
  // Dark: red (Tomato), blue (Blueberry), green (Basil), black.
  for (const dark of ["#d50000", "#3f51b5", "#0b8043", "#000000"])
    expect(inkFor(dark)).toBe("var(--gray-0)");
});

test("a colour that is not #RRGGBB fills with the accent, so its text is the accent's own", () => {
  for (const odd of [null, "", "red", "#fff", "#12345g", "rgb(0 0 0)"]) {
    expect(safeColor(odd)).toBe("var(--color-accent)");
    expect(inkFor(odd)).toBe("var(--color-on-accent)");
  }
});
