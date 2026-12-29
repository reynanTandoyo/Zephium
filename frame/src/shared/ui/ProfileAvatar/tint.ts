/** A person's own avatar colour, 0xRRGGBB, as the stored number. */

/** '#rrggbb', lower case, always six digits. */
export function tintToHex(tint: number): string {
  return `#${tint.toString(16).padStart(6, "0")}`;
}

/** The stored number of a '#rrggbb' colour, or null for anything else. */
export function hexToTint(hex: string): number | null {
  return /^#[0-9a-fA-F]{6}$/u.test(hex) ? parseInt(hex.slice(1), 16) : null;
}

/** True for an integer from 0 to 0xffffff: a colour the native side accepts. */
export function validTint(tint: number | null | undefined): tint is number {
  return typeof tint === "number" && Number.isInteger(tint) && tint >= 0 && tint <= 0xffffff;
}

/** Ink for initials and glyphs on a person's colour: dark on a pale colour,
 *  the theme's white on a dark one. */
export function tintInk(tint: number): string {
  const r = (tint >> 16) & 0xff;
  const g = (tint >> 8) & 0xff;
  const b = tint & 0xff;
  const luma = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return luma > 0.62 ? "oklch(20% 0 0deg)" : "var(--avatar-ink)";
}
