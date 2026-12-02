/**
 * The interface fonts and sizes `ui.font` and `ui.font-size` can name.
 * The bundled faces are open-source (SIL Open Font License, notice in
 * `assets/fonts/`) and load only once one is in use: nothing below is
 * requested at startup unless the stored choice names a face.
 */

export const INTERFACE_FONTS = [
  "system",
  "inter",
  "source-sans",
  "ibm-plex-sans",
  "atkinson",
  "nunito",
  "source-serif",
  "lexend",
  "jetbrains-mono",
] as const;
export type InterfaceFont = (typeof INTERFACE_FONTS)[number];

/** Choices an earlier release stored, and the face each became. */
const RETIRED_FONTS: Readonly<Record<string, InterfaceFont>> = {
  rounded: "nunito",
  serif: "source-serif",
  mono: "jetbrains-mono",
};

/** What a stored `ui.font` means now: a retired id becomes its replacement and
 *  anything unknown is the system font. */
export function canonicalFont(value: string): InterfaceFont {
  if ((INTERFACE_FONTS as readonly string[]).includes(value)) return value as InterfaceFont;
  return RETIRED_FONTS[value] ?? "system";
}

/** Interface sizes, in px. 13 is the default and the base of every token. */
export const FONT_SIZES = ["12", "13", "14", "15", "16", "17", "18"] as const;
export type FontSize = (typeof FONT_SIZES)[number];
export const DEFAULT_FONT_SIZE: FontSize = "13";

/** A stored `ui.font-size`; anything else is the default. */
export function canonicalFontSize(value: string): FontSize {
  return (FONT_SIZES as readonly string[]).includes(value)
    ? (value as FontSize)
    : DEFAULT_FONT_SIZE;
}

type Face = Exclude<InterfaceFont, "system">;

/** The family each bundled face is registered under by its stylesheet. */
const FAMILIES: Readonly<Record<Face, string>> = {
  inter: "Zephium Inter",
  "source-sans": "Zephium Source Sans 3",
  "ibm-plex-sans": "Zephium IBM Plex Sans",
  atkinson: "Zephium Atkinson Hyperlegible Next",
  nunito: "Zephium Nunito",
  "source-serif": "Zephium Source Serif 4",
  lexend: "Zephium Lexend",
  "jetbrains-mono": "Zephium JetBrains Mono",
};

/** One stylesheet per face, so choosing a face costs only that face. */
const SHEETS: Readonly<Record<Face, () => Promise<unknown>>> = {
  inter: () => import("$styles/fonts/inter.css"),
  "source-sans": () => import("$styles/fonts/source-sans-3.css"),
  "ibm-plex-sans": () => import("$styles/fonts/ibm-plex-sans.css"),
  atkinson: () => import("$styles/fonts/atkinson-hyperlegible-next.css"),
  nunito: () => import("$styles/fonts/nunito.css"),
  "source-serif": () => import("$styles/fonts/source-serif-4.css"),
  lexend: () => import("$styles/fonts/lexend.css"),
  "jetbrains-mono": () => import("$styles/fonts/jetbrains-mono.css"),
};

/** A face that has not arrived after this long is shown in the system face. */
const WAIT = 3000;
const loads = new Map<Face, Promise<void>>();
const ready = new Set<string>();

/** Whether a face can be shown at once, without a request. */
export function isFontReady(id: string): boolean {
  return id === "system" || ready.has(id);
}

/**
 * Fetches a face's stylesheet and its Latin file, once. Never rejects: a face
 * that cannot load leaves the system face showing, and a later call tries again.
 */
export function loadFont(id: InterfaceFont): Promise<void> {
  if (id === "system") return Promise.resolve();
  const loading = loads.get(id);
  if (loading) return loading;
  const load = (async () => {
    await SHEETS[id]();
    if ("fonts" in document) await document.fonts.load(`500 13px "${FAMILIES[id]}"`, "Aa");
    ready.add(id);
  })();
  const settled = Promise.race([load, new Promise<void>((done) => setTimeout(done, WAIT))]).catch(
    () => undefined,
  );
  loads.set(id, settled);
  void settled.then(() => {
    if (!ready.has(id)) loads.delete(id);
  });
  return settled;
}
