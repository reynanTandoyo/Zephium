/**
 * Returns the quiet, native-chrome representation of one authoritative URL.
 *
 * Rust's synchronous presentation barrier performs the same `URL.host`
 * projection before revealing page content. Keep this helper strict: an
 * invalid authoritative value should render empty instead of echoing
 * untrusted text into privileged chrome.
 *
 * Fork (T-778): an extension's own page (`chrome-extension://<id>/…`) is
 * named by the extension instead of its 32-letter id, always behind its
 * scheme, so an extension can never pass itself off as a site. Native
 * supplies the name, cleaned for this field, and the barrier verifies it on
 * the same terms.
 */
export function restingAddress(
  url: string | null | undefined,
  extensionName?: string | null,
): string {
  if (!url) return "";
  try {
    const shown = new URL(url);
    return shown.protocol === "chrome-extension:" && extensionName
      ? `chrome-extension://${extensionName}`
      : shown.host;
  } catch {
    return "";
  }
}

export function editingAddress(url: string | null | undefined): string {
  return url ?? "";
}

export type AddressSecurity = "none" | "secure" | "insecure" | "untrusted";

/**
 * True for this computer: `localhost`, any `*.localhost`, `[::1]` and an IPv4
 * address in 127.0.0.0/8. Traffic to these never leaves the machine (T-1557).
 */
function isThisComputer(hostname: string): boolean {
  return (
    hostname === "localhost" ||
    hostname.endsWith(".localhost") ||
    hostname === "[::1]" ||
    /^127(\.\d{1,3}){3}$/.test(hostname)
  );
}

/**
 * Transport standing of one authoritative URL. Anything that is not an exact
 * known web scheme reports `none` rather than guessing, so an internal page or
 * a malformed authoritative value never renders a reassuring lock. An
 * encrypted page whose certificate the person continued past is `untrusted`.
 * Plain http or ws to this computer reports `none`, not `insecure`, because
 * nothing crosses the network; it is never `secure`.
 */
export function addressSecurity(
  url: string | null | undefined,
  certificateException = false,
): AddressSecurity {
  if (!url) return "none";
  try {
    const shown = new URL(url);
    switch (shown.protocol) {
      case "https:":
      case "wss:":
        return certificateException ? "untrusted" : "secure";
      case "http:":
      case "ws:":
        return isThisComputer(shown.hostname) ? "none" : "insecure";
      default:
        return "none";
    }
  } catch {
    return "none";
  }
}

/**
 * True when the page in front has a site to describe: any web address, over
 * http, https, ws or wss, including this computer (T-1570). An internal page,
 * an extension page, a blank page, an empty or a malformed address has none.
 */
export function hasSite(url: string | null | undefined): boolean {
  if (!url) return false;
  try {
    switch (new URL(url).protocol) {
      case "http:":
      case "https:":
      case "ws:":
      case "wss:":
        return true;
      default:
        return false;
    }
  } catch {
    return false;
  }
}

/** What the site panel is told about the page in front, when it has a site. */
export type SitePage = {
  url: string;
  security: AddressSecurity;
  /** What is wrong with the connection, in words; null when nothing is. */
  warning: string | null;
  capture: { camera: string; microphone: string } | null;
  privateWindow: boolean;
  /** The page's own zoom, once it has one, and what pages show at otherwise. */
  zoom: number | null;
  standardZoom: number;
};
