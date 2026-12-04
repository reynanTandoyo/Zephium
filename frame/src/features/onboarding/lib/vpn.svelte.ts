import { isVpnExtension, type VpnExtensionId } from "$domain/extensions";

/** The VPN extension the person picked in setup, kept until setup finishes
 *  and its store page is opened. Nothing is installed from here. */
let picked = $state<VpnExtensionId | null>(null);

export const chosen = (): VpnExtensionId | null => picked;

/** Takes a listed VPN extension or null; anything else is ignored. */
export function choose(id: string | null): void {
  if (id === null) picked = null;
  else if (isVpnExtension(id)) picked = id;
}

export function reset(): void {
  picked = null;
}
