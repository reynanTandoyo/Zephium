import { commands } from "$shared/ipc/bindings";
import { remembered } from "$domain/remembered";
import {
  panelsKey,
  parsePanels,
  pinPanel,
  serializePanels,
  unpinPanel,
  type PanelEntry,
  type PinResult,
} from "./web-panels";

export type { PanelEntry, PinResult };

/** The profile's pinned panels, in the order they were pinned. Reactive. */
export function list(profile: string): PanelEntry[] {
  return parsePanels(remembered.get(panelsKey(profile)));
}

function save(profile: string, next: readonly PanelEntry[]) {
  if (next.length === 0) remembered.remove(panelsKey(profile));
  else remembered.set(panelsKey(profile), serializePanels(next));
}

/** Pins a page as a side panel for the profile. */
export function pin(profile: string, url: string, title: string): PinResult {
  const { list: next, result } = pinPanel(list(profile), url, title);
  if (result === "added") save(profile, next);
  return result;
}

export function unpin(profile: string, url: string) {
  save(profile, unpinPanel(list(profile), url));
}

export type PanelRect = { x: number; y: number; width: number; height: number };

/** Shows the panel's page over `rect`, the column slot as measured in window coordinates. */
export const show = (url: string, rect: PanelRect) =>
  void commands.webPanelShow(url, rect).catch(() => {});

/** Replaceable geometry fact; Rust ignores a stale generation. */
export const setRect = (rect: PanelRect, generation: number) =>
  void commands.webPanelSetRect(rect, generation).catch(() => {});

export const hide = () => void commands.webPanelHide().catch(() => {});
