/** Format an integer with a space as the thousand separator (e.g. `120 000`). */
function formatSpacedInteger(value: number): string {
  const rounded = Math.round(value);
  const sign = rounded < 0 ? "-" : "";
  const digits = String(Math.abs(rounded));
  return sign + digits.replace(/\B(?=(\d{3})+(?!\d))/gu, " ");
}

/**
 * Format a token count concisely with `K`/`M`, using a dot decimal separator
 * and space thousand separator (e.g. `100K`, `125.5K`, `1M`).
 */
export function formatCompactTokens(tokens: number): string {
  const value = Math.max(0, tokens);
  if (value >= 1_000_000) {
    return formatScaled(value / 1_000_000, "M");
  }
  if (value >= 1_000) {
    return formatScaled(value / 1_000, "K");
  }
  return formatSpacedInteger(value);
}

function formatScaled(scaled: number, suffix: "K" | "M"): string {
  const fixed = scaled.toFixed(1);
  const [whole, frac] = fixed.split(".");
  const spacedWhole = formatSpacedInteger(Number(whole));
  return frac === "0" ? `${spacedWhole}${suffix}` : `${spacedWhole}.${frac}${suffix}`;
}
