import { expect, test } from "vitest";
import { hexToTint, tintInk, tintToHex, validTint } from "../tint";

test("a colour number and its '#rrggbb' text convert both ways", () => {
  for (const tint of [0, 0x3366cc, 0xffffff]) {
    expect(hexToTint(tintToHex(tint))).toBe(tint);
  }
  expect(tintToHex(0)).toBe("#000000");
  expect(tintToHex(0x3366cc)).toBe("#3366cc");
  expect(hexToTint("#3366CC")).toBe(0x3366cc);
});

test("text that is not '#' and six hex digits gives null", () => {
  for (const text of ["3366cc", "#3366c", "#3366ccff", "#3366gg", "#3366c ", "", "#", "#fff"]) {
    expect(hexToTint(text)).toBeNull();
  }
});

test("only integers from 0 to 0xffffff are valid colour numbers", () => {
  expect(validTint(0)).toBe(true);
  expect(validTint(0xffffff)).toBe(true);
  expect(validTint(0x1000000)).toBe(false);
  expect(validTint(-1)).toBe(false);
  expect(validTint(1.5)).toBe(false);
  expect(validTint(null)).toBe(false);
  expect(validTint(undefined)).toBe(false);
});

test("a pale colour gets dark ink and a dark colour gets the theme's ink", () => {
  expect(tintInk(0xffffff)).toBe("oklch(20% 0 0deg)");
  expect(tintInk(0x000000)).toBe("var(--avatar-ink)");
});
