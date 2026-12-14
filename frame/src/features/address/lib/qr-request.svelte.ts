import { SvelteURL } from "svelte/reactivity";

/** Active page QR popover state (fork T-952). Only http/https pages are accepted. */
export type QrTarget = {
  url: string;
  host: string;
};

let current = $state<QrTarget | null>(null);

export function qrTargetFor(url: string | null | undefined): QrTarget | null {
  if (!url) return null;
  let parsed: SvelteURL;
  try {
    parsed = new SvelteURL(url);
  } catch {
    return null;
  }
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
