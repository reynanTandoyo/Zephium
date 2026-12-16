import { openFloatCard } from "$domain/surface";

/**
 * The QR card for a page (fork T-952, T-1104). Only http/https pages are
 * accepted; the card floats in its own window over the visible page, so the
 * page never leaves the screen and the chrome is not held modal.
 */
function qrUrlFor(url: string | null | undefined): string | null {
  if (!url) return null;
  // A one-off parse, not reactive state: `URL.parse` keeps Svelte's
  // reactive URL out of the browser's startup code.
  const parsed = URL.parse(url);
  if (!parsed) return null;
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
  return parsed.href;
}

export const qrRequest = {
  /** Resolves true when the shell admitted the card; a non-web URL opens nothing. */
  open(url: string | null | undefined): Promise<boolean> {
    const target = qrUrlFor(url);
    if (!target) return Promise.resolve(false);
    return openFloatCard({ kind: "qr", url: target }, { type: "page" });
  },
};
