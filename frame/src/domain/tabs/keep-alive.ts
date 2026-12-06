/** Fork: Essentials that may be kept running in the background at once. */
export const MAX_KEEP_ALIVE = 4;

/**
 * The host an Essential is kept running by, in the form native stores in
 * `essentials.keep_alive`. Mirrors `zephium_core::time::normalize_site`: web
 * pages only, no IP address, trailing dots and a leading `www.` dropped.
 */
export function keepAliveHost(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    let host = parsed.hostname.replace(/\.+$/, "");
    if (host === "" || host.startsWith("[") || /^\d+(\.\d+){3}$/.test(host)) return null;
    if (host.startsWith("www.")) host = host.slice(4);
    return host.length <= 253 && host.includes(".") ? host : null;
  } catch {
    return null;
  }
}

/** The sites a stored `essentials.keep_alive` value names, one host per line. */
export function keptSites(stored: string): string[] {
  return stored.split("\n").filter((site) => site !== "");
}
