/** Active page QR popover state (fork T-952). Only http/https pages are accepted. */
export type QrTarget = {
  url: string;
  host: string;
};

let current = $state<QrTarget | null>(null);

function qrTargetFor(url: string | null | undefined): QrTarget | null {
  if (!url) return null;
  // A one-off parse, not reactive state: `URL.parse` keeps Svelte's
  // reactive URL out of the browser's startup code.
  const parsed = URL.parse(url);
  if (!parsed) return null;
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
  return { url: parsed.href, host: parsed.host };
}

export const qrRequest = {
  current: (): QrTarget | null => current,
  open(url: string | null | undefined): boolean {
    const target = qrTargetFor(url);
    if (!target) {
      current = null;
      return false;
    }
    current = target;
    return true;
  },
  close(): void {
    current = null;
  },
};
