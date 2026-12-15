/**
 * The languages a page can be translated into (fork T-959). Mirrors the
 * target table of `zephium-work-composition`'s `page_assist::translate`: the
 * backend refuses any tag not listed there, so this list only offers.
 */
export const TRANSLATE_TARGETS = [
  "ar",
  "cs",
  "de",
  "en",
  "es",
  "fr",
  "hi",
  "id",
  "it",
  "ja",
  "ko",
  "nl",
  "pl",
  "pt",
  "pt-BR",
  "ru",
  "sv",
  "tr",
  "uk",
  "vi",
  "zh-CN",
  "zh-TW",
] as const;

export type TranslateTarget = (typeof TRANSLATE_TARGETS)[number];

/** The target for an interface locale: the exact tag, else its base language, else English. */
export function defaultTarget(locale: string | null | undefined): TranslateTarget {
  const wanted = (locale ?? "").replace("_", "-").toLowerCase();
  const exact = TRANSLATE_TARGETS.find((tag) => tag.toLowerCase() === wanted);
  if (exact) return exact;
  const base = wanted.split("-")[0];
  return TRANSLATE_TARGETS.find((tag) => tag.toLowerCase() === base) ?? "en";
}

/** A language's name in the interface language; the bare tag when the engine has none. */
export function languageName(tag: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: "language" }).of(tag) ?? tag;
  } catch {
    return tag;
  }
}
