import { readFileSync } from "node:fs";
import { expect, test } from "vitest";
import {
  DEFAULT_FONT_SIZE,
  FONT_SIZES,
  INTERFACE_FONTS,
  canonicalFont,
  canonicalFontSize,
} from "../fonts";

const rust = readFileSync(
  new URL("../../../../../crates/zephium-core/src/preferences.rs", import.meta.url),
  "utf8",
);
/** The string list a Rust `pub const NAME: &[&str] = &[...]` holds. */
const rustList = (name: string) =>
  [
    ...(
      new RegExp(`pub const ${name}: &\\[&str\\] = &\\[([^\\]]*)\\]`, "u").exec(rust)?.[1] ?? ""
    ).matchAll(/"([^"]+)"/gu),
  ].map((match) => match[1]);

test("the sizes are 12 to 18 and match what Rust admits", () => {
  expect(FONT_SIZES).toEqual(["12", "13", "14", "15", "16", "17", "18"]);
  expect(rustList("INTERFACE_SIZES")).toEqual([...FONT_SIZES]);
  expect(DEFAULT_FONT_SIZE).toBe("13");
});

test("the fonts are the system face and eight bundled ones, matching Rust", () => {
  expect(INTERFACE_FONTS).toHaveLength(9);
  expect(INTERFACE_FONTS[0]).toBe("system");
  expect(rustList("INTERFACE_FONTS")).toEqual([...INTERFACE_FONTS]);
  expect(new Set(INTERFACE_FONTS).size).toBe(INTERFACE_FONTS.length);
});

test("an interface size stored by an earlier release or by mistake still means something", () => {
  for (const size of ["13", "14", "15"]) expect(canonicalFontSize(size)).toBe(size);
  for (const size of FONT_SIZES) expect(canonicalFontSize(size)).toBe(size);
  for (const bad of ["", "11", "19", "015", "large", "15px", " 16"])
    expect(canonicalFontSize(bad), bad).toBe("13");
});

test("a retired interface font becomes the bundled face of its kind", () => {
  expect(canonicalFont("rounded")).toBe("nunito");
  expect(canonicalFont("serif")).toBe("source-serif");
  expect(canonicalFont("mono")).toBe("jetbrains-mono");
  expect(canonicalFont("system")).toBe("system");
  for (const font of INTERFACE_FONTS) expect(canonicalFont(font)).toBe(font);
  for (const bad of ["", "Inter", "comic-sans", "inter,serif"])
    expect(canonicalFont(bad), bad).toBe("system");
});

test("every bundled face has its stylesheet and a licence text beside the notice", () => {
  const files = (name: string) =>
    readFileSync(new URL(`../../../../../${name}`, import.meta.url), "utf8");
  const notice = files("assets/fonts/NOTICE");
  for (const slug of [
    "inter",
    "source-sans-3",
    "ibm-plex-sans",
    "atkinson-hyperlegible-next",
    "nunito",
    "source-serif-4",
    "lexend",
    "jetbrains-mono",
  ]) {
    expect(files(`assets/fonts/OFL-${slug}.txt`)).toContain("SIL OPEN FONT LICENSE Version 1.1");
    expect(notice).toContain(`OFL-${slug}.txt`);
    const sheet = files(`frame/src/styles/fonts/${slug}.css`);
    expect(sheet).toContain("@font-face");
    // Served from the frame's own origin: no remote source in any stylesheet.
    expect(sheet).not.toMatch(/https?:\/\//u);
    expect(files("desktop/tauri.conf.json")).toContain(`licenses/fonts/OFL-${slug}.txt`);
  }
});
