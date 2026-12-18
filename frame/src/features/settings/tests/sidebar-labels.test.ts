import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

/** The message catalogs are read straight from disk: a language that is
 *  missing a key falls back to English at runtime, so no test would fail. */
function catalog(locale: string): Record<string, string> {
  const file = new URL(`../../../../messages/${locale}.json`, import.meta.url);
  return JSON.parse(readFileSync(file, "utf8")) as Record<string, string>;
}

const locales = ["de", "es", "fr", "it", "ja", "ko", "pt-BR", "ru", "tr", "uk", "zh-CN", "zh-TW"];
const english = catalog("en");
const sectionKeys = Object.keys(english).filter((key) => key.startsWith("section_"));
const colourKeys = Object.keys(english).filter((key) => key.startsWith("colour"));
const placeholders = (text: string) =>
  [...text.matchAll(/\{(\w+)\}/gu)].map((match) => match[1]).sort();

describe("settings sidebar labels", () => {
  it.each(locales)("%s translates every sidebar section", (locale) => {
    const strings = catalog(locale);
    expect(sectionKeys.filter((key) => !(key in strings))).toEqual([]);
  });

  it.each(locales)("%s translates the Colours sidebar item", (locale) => {
    expect(catalog(locale).section_colours).not.toBe(english.section_colours);
  });

  it.each(locales)("%s translates the Colours page and keeps its placeholders", (locale) => {
    const strings = catalog(locale);
    for (const key of colourKeys) {
      const text = strings[key] ?? "";
      expect(text, key).not.toBe("");
      expect(placeholders(text), key).toEqual(placeholders(english[key] ?? ""));
    }
  });
});

describe("message catalogs", () => {
  it.each(locales)("%s has every English key with the same placeholders", (locale) => {
    const strings = catalog(locale);
    const missing = Object.keys(english).filter((key) => !(key in strings));
    expect(missing).toEqual([]);
    for (const [key, text] of Object.entries(english)) {
      expect(placeholders(strings[key] ?? ""), key).toEqual(placeholders(text));
    }
  });
});
