/**
 * Derives a readable default display name from an email address.
 *
 * Drops any `+tag` suffix from the local part, splits on `.`, `_`, `-` and `+`,
 * and capitalises the first character of each word while preserving the rest.
 */
export function defaultDisplayName(email: string): string {
  const trimmed = email.trim();
  const at = trimmed.indexOf("@");
  if (at <= 0) {
    return trimmed;
  }

  const local = trimmed.slice(0, at);
  const plus = local.indexOf("+");
  const base = plus >= 0 ? local.slice(0, plus) : local;
  const words = base
    .replace(/[._\-+]+/g, " ")
    .trim()
    .split(/\s+/)
    .filter((word) => word.length > 0);

  if (words.length === 0) {
    return trimmed;
  }

  return words.map((word) => word.slice(0, 1).toUpperCase() + word.slice(1)).join(" ");
}
