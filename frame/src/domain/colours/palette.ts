import * as m from "$shared/i18n/messages";

/** A named colour that ships with Zephium. */
export type PaletteColour = { id: string; hex: string; name: () => string };

/** The 24 default colours, in the order every colour menu shows them. */
export const DEFAULT_COLOURS: readonly PaletteColour[] = [
  { id: "tomato", hex: "#d50000", name: m.colour_tomato },
  { id: "flamingo", hex: "#e67c73", name: m.colour_flamingo },
  { id: "tangerine", hex: "#f4511e", name: m.colour_tangerine },
  { id: "pumpkin", hex: "#ef6c00", name: m.colour_pumpkin },
  { id: "mango", hex: "#f09300", name: m.colour_mango },
  { id: "banana", hex: "#f6bf26", name: m.colour_banana },
  { id: "citron", hex: "#c0ca33", name: m.colour_citron },
  { id: "avocado", hex: "#7cb342", name: m.colour_avocado },
  { id: "sage", hex: "#33b679", name: m.colour_sage },
  { id: "basil", hex: "#0b8043", name: m.colour_basil },
  { id: "eucalyptus", hex: "#009688", name: m.colour_eucalyptus },
  { id: "peacock", hex: "#039be5", name: m.colour_peacock },
  { id: "cobalt", hex: "#3b6fd4", name: m.colour_cobalt },
  { id: "blueberry", hex: "#3f51b5", name: m.colour_blueberry },
  { id: "lavender", hex: "#7986cb", name: m.colour_lavender },
  { id: "wisteria", hex: "#b39ddb", name: m.colour_wisteria },
  { id: "amethyst", hex: "#9e69af", name: m.colour_amethyst },
  { id: "grape", hex: "#8e24aa", name: m.colour_grape },
  { id: "radicchio", hex: "#ad1457", name: m.colour_radicchio },
  { id: "cherry", hex: "#d81b60", name: m.colour_cherry },
  { id: "cocoa", hex: "#795548", name: m.colour_cocoa },
  { id: "birch", hex: "#a79b8e", name: m.colour_birch },
  { id: "graphite", hex: "#616161", name: m.colour_graphite },
  { id: "storm", hex: "#546e7a", name: m.colour_storm },
];
