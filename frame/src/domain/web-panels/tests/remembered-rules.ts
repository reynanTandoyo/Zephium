/**
 * The bounds Rust puts on `ui.remembered` (`zephium_core::remembered`), restated
 * for a test that a panel list always fits them.
 */
export function remembered_allowed(value: string): boolean {
  if (value === "") return true;
  if (new TextEncoder().encode(value).length > 16 * 1024) return false;
  let parsed: unknown;
  try {
    parsed = JSON.parse(value);
  } catch {
    return false;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return false;
  const entries = Object.entries(parsed as Record<string, unknown>);
  return (
    entries.length <= 64 &&
    entries.every(
      ([key, text]) =>
        key.length > 0 &&
        key.length <= 64 &&
        /^[a-z0-9._:-]+$/.test(key) &&
        typeof text === "string" &&
        Array.from(text).length <= 4096 &&
        // eslint-disable-next-line no-control-regex
        !/[\u0000-\u001f\u007f]/.test(text),
    )
  );
}
