import { describe, expect, it } from "vitest";
import { defaultTarget, languageName, TRANSLATE_TARGETS } from "$session/translate-languages";

describe("translate languages", () => {
  it("picks the interface language, its base language, or English", () => {
    expect(defaultTarget("de")).toBe("de");
    expect(defaultTarget("pt-BR")).toBe("pt-BR");
    expect(defaultTarget("zh_TW")).toBe("zh-TW");
    expect(defaultTarget("de-AT")).toBe("de");
    expect(defaultTarget("xx")).toBe("en");
    expect(defaultTarget(null)).toBe("en");
  });

  it("offers every interface language Zephium is translated into", () => {
    for (const tag of [
      "de",
      "es",
      "fr",
      "it",
      "ja",
      "ko",
      "pt-BR",
      "ru",
      "tr",
      "uk",
      "zh-CN",
      "zh-TW",
    ]) {
      expect(TRANSLATE_TARGETS).toContain(tag);
    }
  });

  it("names a language in the interface language", () => {
    expect(languageName("de", "en")).toBe("German");
    expect(languageName("fr", "de")).toBe("Französisch");
    expect(languageName("not a tag!", "en")).toBe("not a tag!");
  });
});
