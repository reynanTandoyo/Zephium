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
