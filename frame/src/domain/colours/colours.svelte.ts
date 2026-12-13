import { preferences } from "$domain/preferences";
import { DEFAULT_COLOURS } from "./palette";
import {
  MAX_CUSTOM_COLOURS,
  normalizeHex,
  parseCustom,
  serializeCustom,
  validName,
  type CustomColour,
} from "./custom";

const KEY = "ui.custom-colours";

/** Why a custom colour was not saved. */
export type ColourError = "invalid" | "duplicate" | "full" | "failed";

/** The person's own colours, in the order they were added. */
export const custom = (): CustomColour[] => parseCustom(preferences.value(KEY));

/** Every colour a menu offers: the named defaults, then the custom ones. */
export const all = (): CustomColour[] => [
  ...DEFAULT_COLOURS.map((entry) => ({ hex: entry.hex, name: entry.name() })),
  ...custom(),
];

/** The name of a colour, or null when it is not in the palette. */
export function nameOf(hex: string): string | null {
  const wanted = hex.toLowerCase();
  return all().find((entry) => entry.hex === wanted)?.name ?? null;
}

function channels(hex: string): [number, number, number] {
  const value = Number.parseInt(hex.slice(1), 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

/** The default colour closest to this one (smallest squared RGB distance). */
export function nearestDefault(hex: string) {
  const [red, green, blue] = channels(normalizeHex(hex) ?? "#000000");
  let best = DEFAULT_COLOURS[0]!;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (const entry of DEFAULT_COLOURS) {
    const [r, g, b] = channels(entry.hex);
    const distance = (r - red) ** 2 + (g - green) ** 2 + (b - blue) ** 2;
    if (distance < bestDistance) {
      best = entry;
      bestDistance = distance;
    }
  }
  return best;
}

async function save(list: CustomColour[]): Promise<ColourError | null> {
  const next = serializeCustom(list);
  await preferences.set(KEY, next);
  return preferences.value(KEY) === next ? null : "failed";
}

/** Adds a colour with a name to the palette. */
export async function addCustom(hex: string, name: string): Promise<ColourError | null> {
  const normal = normalizeHex(hex);
  const trimmed = name.trim();
  if (normal === null || !validName(trimmed)) return "invalid";
  const list = custom();
  if (DEFAULT_COLOURS.some((entry) => entry.hex === normal) || list.some((e) => e.hex === normal))
    return "duplicate";
  if (list.length >= MAX_CUSTOM_COLOURS) return "full";
  return save([...list, { hex: normal, name: trimmed }]);
}

/** Gives a custom colour a new name. */
export async function renameCustom(hex: string, name: string): Promise<ColourError | null> {
  const trimmed = name.trim();
  if (!validName(trimmed)) return "invalid";
  const wanted = hex.toLowerCase();
  const list = custom();
  if (!list.some((entry) => entry.hex === wanted)) return "failed";
  return save(list.map((entry) => (entry.hex === wanted ? { hex: wanted, name: trimmed } : entry)));
}

/** Removes a custom colour from the palette. */
export async function removeCustom(hex: string): Promise<ColourError | null> {
  const wanted = hex.toLowerCase();
  const list = custom();
  if (!list.some((entry) => entry.hex === wanted)) return "failed";
  return save(list.filter((entry) => entry.hex !== wanted));
}
