/** A calendar colour from the server, or the accent when it is not `#RRGGBB`. */
export const safeColor = (color: string | null): string =>
  color !== null && /^#[0-9a-f]{6}$/iu.test(color) ? color : "var(--color-accent)";

/**
 * Fork (T-977): the text colour on a solid fill of `color`, like Google
 * Calendar: near-black on light colours, white on dark ones, chosen by WCAG
 * relative luminance (black wins above 0.179). A colour that is not `#RRGGBB`
 * fills with the accent, so its text is the accent's own.
 */
export function inkFor(color: string | null): string {
  if (color === null || !/^#[0-9a-f]{6}$/iu.test(color)) return "var(--color-on-accent)";
  const channel = (offset: number) => {
    const value = Number.parseInt(color.slice(offset, offset + 2), 16) / 255;
    return value <= 0.039_28 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  const luminance = 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
  return luminance > 0.179 ? "var(--gray-950)" : "var(--gray-0)";
}
