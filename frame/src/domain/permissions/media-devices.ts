import type { MediaDeviceKindView, SiteMediaDevicesView } from "$shared/ipc/bindings";
import { commands } from "$shared/ipc/bindings";

/**
 * Fork (T-787): the camera and microphone `origin` uses in the focused
 * profile, with the devices its page in front can name; the actor picks the
 * profile. Null when they cannot be read right now.
 */
export async function get(origin: string): Promise<SiteMediaDevicesView | null> {
  try {
    const result = await commands.siteMediaDevices(origin);
    return result.status === "ok" ? result.data : null;
  } catch {
    return null;
  }
}

/** Chooses the device `origin` uses; null goes back to the automatic choice.
 *  True once the choice is kept. */
export async function set(
  origin: string,
  kind: MediaDeviceKindView,
  label: string | null,
): Promise<boolean> {
  try {
    const result = await commands.siteMediaDeviceSet(origin, kind, label);
    return result.status === "ok" && result.data;
  } catch {
    return false;
  }
}

/** The USB vendor and product id Windows appends to a device's name. */
const USB_ID = /\s*\([0-9a-f]{4}:[0-9a-f]{4}\)$/iu;

/**
 * Fork (T-795): how each device label reads in the site panel, by label.
 * The trailing USB id ("HP True Vision FHD Camera (30c9:00c9)") is dropped,
 * except where two of `labels` would then read the same: those keep it, so
 * they can still be told apart. The label itself stays the device's key.
 */
export function deviceNames(labels: Iterable<string>): Map<string, string> {
  const unique = [...new Set(labels)];
  const bare = (label: string) => label.replace(USB_ID, "") || label;
  const readers = new Map<string, number>();
  for (const label of unique) readers.set(bare(label), (readers.get(bare(label)) ?? 0) + 1);
  return new Map(
    unique.map((label) => [label, (readers.get(bare(label)) ?? 0) > 1 ? label : bare(label)]),
  );
}
